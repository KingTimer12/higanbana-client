/* metal_backend.m — backend Metal (macOS): device/fila por contexto, CAMetalLayer da view por
 * janela, quads/imagens/glyphs instanciados, shaders do usuário (MSL do naga) com backdrop.
 *
 * Quadro: begin_frame pega o drawable; submit grava e envia um command buffer (sem present);
 * end_frame apresenta. Janela oculta: o quadro vai para uma textura offscreen e não há present
 * (hg_window_occluded = 1), como o D3D que desenha e recebe DXGI_STATUS_OCCLUDED. Até HG_MTL_FRAMES quadros em
 * voo: cada um usa seu próprio conjunto de buffers de instância (semáforo).
 * Atualizações de textura (atlas, imagens) vão por blit na fila: a ordem da fila garante que
 * quadros já enviados ainda veem o conteúdo antigo. */
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/CAMetalLayer.h>
#include "backend.h"
#include "context.h"
#include "draw_list.h"
#include "error.h"
#include "glyph_frame.h"
#include "hgui_backend.h"
#include "image.h"
#include "metal_shaders.h"
#include "shader.h"
#include "window.h"
#include <stdlib.h>
#include <string.h>

#define HG_MTL_FRAMES 3
#define HG_MTL_FORMAT MTLPixelFormatBGRA8Unorm
/* Margem copiada em volta do retângulo do shader com backdrop (pixels), para blur/refração. */
#define HG_BACKDROP_MARGIN 64.0f

/* Região do atlas a subir: linhas compactas (pitch alinhado a 4) no rascunho de upload. */
typedef struct glyph_upload {
    uint32_t x, y, w, h;
    size_t   offset;
    uint32_t pitch;
} glyph_upload;

/* Buffer que só cresce (shared: CPU escreve, GPU lê). */
static id<MTLBuffer> grow(id<MTLDevice> dev, id<MTLBuffer> buf, size_t need, uint64_t* bytes) {
    if (buf && buf.length >= need) return buf;
    size_t cap = 4096;
    while (cap < need) cap *= 2;
    if (buf) *bytes -= buf.length;
    id<MTLBuffer> b = [dev newBufferWithLength:cap options:MTLResourceStorageModeShared];
    if (b) *bytes += b.length;
    return b;
}

/* ---- Objetos do backend ------------------------------------------------------ */

@interface HGMtlFrame : NSObject
@property(nonatomic, strong) id<MTLBuffer> quads;
@property(nonatomic, strong) id<MTLBuffer> images;
@property(nonatomic, strong) id<MTLBuffer> glyphs;
@property(nonatomic, strong) id<MTLBuffer> upload;
@end
@implementation HGMtlFrame
@end

@interface HGMtlDevice : NSObject {
@public
    hg_glyph_frame* glyph_frame;
    glyph_upload*   uploads;
    uint32_t        upload_count, upload_cap;
    uint8_t*        upload_bytes; /* rascunho na CPU antes de ir para o buffer do quadro */
    size_t          upload_len, upload_cap_bytes;
    hg_quad*        quad_scratch;
    uint32_t        quad_cap;
    hg_image_draw*  image_items;
    hg_image**      image_refs;
    uint32_t        image_cap;
    uint64_t        buffer_bytes;  /* buffers dos quadros */
    uint64_t        texture_bytes; /* imagens + atlas */
    uint32_t        frame_slot;
}
@property(nonatomic, strong) id<MTLDevice> device;
@property(nonatomic, strong) id<MTLCommandQueue> queue;
@property(nonatomic, strong) id<MTLRenderPipelineState> quadPipe;
@property(nonatomic, strong) id<MTLRenderPipelineState> imagePipe;
@property(nonatomic, strong) id<MTLRenderPipelineState> glyphPipe;
@property(nonatomic, strong) id<MTLSamplerState> linear;
@property(nonatomic, strong) id<MTLTexture> atlas;
@property(nonatomic, strong) id<MTLTexture> empty; /* 1x1 transparente: shader sem backdrop */
@property(nonatomic, strong) NSArray<HGMtlFrame*>* frames;
@property(nonatomic, strong) dispatch_semaphore_t inflight;
@end
@implementation HGMtlDevice
- (void)dealloc {
    if (glyph_frame) hg__glyph_frame_delete(glyph_frame);
    free(uploads);
    free(upload_bytes);
    free(quad_scratch);
    free(image_items);
    free(image_refs);
}
@end

@interface HGMtlSurface : NSObject {
@public
    hg_color clear;
    int      cleared; /* o quadro atual já passou pelo clear */
    int      vsync;
}
@property(nonatomic, strong) CAMetalLayer* layer;
@property(nonatomic, strong) id<CAMetalDrawable> drawable; /* nil = sem present neste quadro */
@property(nonatomic, strong) id<MTLTexture> offscreen;      /* alvo do quadro com a janela oculta */
@property(nonatomic, strong) id<MTLTexture> target;         /* nil = quadro pulado */
@property(nonatomic, strong) id<MTLTexture> backdrop;
@end
@implementation HGMtlSurface
@end

static HGMtlDevice* device_of(hg_context* ctx) { return (__bridge HGMtlDevice*)ctx->backend_data; }
static HGMtlSurface* surface_of(hg_window* win) { return (__bridge HGMtlSurface*)win->surface; }

/* ---- Probe / device ------------------------------------------------------------ */

static void write_adapter(hg_backend_info* info, id<MTLDevice> dev) {
    if (!info) return;
    const char* name = dev.name.UTF8String;
    strncpy(info->adapter, name ? name : "", sizeof info->adapter - 1);
    info->adapter[sizeof info->adapter - 1] = 0;
}

static int metal_probe(hg_backend_info* info) {
    @autoreleasepool {
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        if (!dev) return 0;
        write_adapter(info, dev);
        return 1;
    }
}

static id<MTLRenderPipelineState> make_pipeline(id<MTLDevice> dev, id<MTLLibrary> lib, NSString* vs, NSString* fs,
                                                NSError** err) {
    MTLRenderPipelineDescriptor* d = [[MTLRenderPipelineDescriptor alloc] init];
    d.vertexFunction = [lib newFunctionWithName:vs];
    d.fragmentFunction = [lib newFunctionWithName:fs];
    if (!d.vertexFunction || !d.fragmentFunction) return nil;
    MTLRenderPipelineColorAttachmentDescriptor* c = d.colorAttachments[0];
    c.pixelFormat = HG_MTL_FORMAT;
    c.blendingEnabled = YES; /* alfa pré-multiplicado */
    c.rgbBlendOperation = c.alphaBlendOperation = MTLBlendOperationAdd;
    c.sourceRGBBlendFactor = c.sourceAlphaBlendFactor = MTLBlendFactorOne;
    c.destinationRGBBlendFactor = c.destinationAlphaBlendFactor = MTLBlendFactorOneMinusSourceAlpha;
    return [dev newRenderPipelineStateWithDescriptor:d error:err];
}

static hg_result metal_create(hg_context* ctx) {
    @autoreleasepool {
        HGMtlDevice* d = [[HGMtlDevice alloc] init];
        d.device = MTLCreateSystemDefaultDevice();
        if (!d.device) return hg__fail(HG_ERR_UNAVAILABLE, "metal: sem device");
        write_adapter(&ctx->info, d.device);
        d.queue = [d.device newCommandQueue];
        NSError* err = nil;
        id<MTLLibrary> lib = [d.device newLibraryWithSource:@(k_hg_metal_shaders) options:nil error:&err];
        if (!lib) return hg__fail(HG_ERR_DEVICE, "metal: shaders internos não compilaram");
        d.quadPipe = make_pipeline(d.device, lib, @"quad_vs", @"quad_fs", &err);
        d.imagePipe = make_pipeline(d.device, lib, @"image_vs", @"image_fs", &err);
        d.glyphPipe = make_pipeline(d.device, lib, @"glyph_vs", @"glyph_fs", &err);
        if (!d.queue || !d.quadPipe || !d.imagePipe || !d.glyphPipe)
            return hg__fail(HG_ERR_DEVICE, "metal: pipelines falharam");
        MTLSamplerDescriptor* s = [[MTLSamplerDescriptor alloc] init];
        s.minFilter = s.magFilter = MTLSamplerMinMagFilterLinear;
        s.sAddressMode = s.tAddressMode = MTLSamplerAddressModeClampToEdge;
        d.linear = [d.device newSamplerStateWithDescriptor:s];
        NSMutableArray* frames = [NSMutableArray arrayWithCapacity:HG_MTL_FRAMES];
        for (int i = 0; i < HG_MTL_FRAMES; i++) [frames addObject:[[HGMtlFrame alloc] init]];
        d.frames = frames;
        d.inflight = dispatch_semaphore_create(HG_MTL_FRAMES);
        d->glyph_frame = hg__glyph_frame_new();
        if (!d->glyph_frame) return hg__fail(HG_ERR_OOM, "metal: sem memória");
        ctx->backend_data = (void*)CFBridgingRetain(d);
    }
    return HG_OK;
}

/* Espera a GPU terminar tudo o que foi enviado. */
static void drain(HGMtlDevice* d) {
    id<MTLCommandBuffer> cb = [d.queue commandBuffer];
    [cb commit];
    [cb waitUntilCompleted];
}

static void metal_destroy(hg_context* ctx) {
    if (!ctx->backend_data) return;
    @autoreleasepool {
        HGMtlDevice* d = CFBridgingRelease(ctx->backend_data);
        ctx->backend_data = NULL;
        drain(d);
    }
}

/* ---- Superfície ------------------------------------------------------------------ */

static void set_drawable_size(HGMtlSurface* s, uint32_t w, uint32_t h) {
    CGSize size = CGSizeMake(w ? w : 1, h ? h : 1);
    if (!CGSizeEqualToSize(s.layer.drawableSize, size)) s.layer.drawableSize = size;
}

static hg_result metal_attach(hg_context* ctx, hg_window* win) {
    @autoreleasepool {
        NSView* view = (__bridge NSView*)win->hwnd;
        CALayer* layer = view.layer;
        if (![layer isKindOfClass:[CAMetalLayer class]]) return hg__fail(HG_ERR_DEVICE, "metal: a view não tem CAMetalLayer");
        HGMtlSurface* s = [[HGMtlSurface alloc] init];
        s.layer = (CAMetalLayer*)layer;
        s.layer.device = device_of(ctx).device;
        s.layer.pixelFormat = HG_MTL_FORMAT;
        s.layer.framebufferOnly = NO; /* backdrop e leitura copiam do drawable */
        s.layer.maximumDrawableCount = 3;
        s.layer.allowsNextDrawableTimeout = YES;
        s.layer.opaque = YES;
        CGColorSpaceRef srgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        s.layer.colorspace = srgb; /* cores iguais às do Windows: sem conversão de perfil */
        CGColorSpaceRelease(srgb);
        s.layer.contentsScale = win->dpi_scale;
        s->vsync = 1;
        s.layer.displaySyncEnabled = YES;
        set_drawable_size(s, win->width, win->height);
        win->surface = (void*)CFBridgingRetain(s);
    }
    return HG_OK;
}

static void metal_detach(hg_context* ctx, hg_window* win) {
    if (!win->surface) return;
    @autoreleasepool {
        HGMtlSurface* s = CFBridgingRelease(win->surface);
        win->surface = NULL;
        s.drawable = nil;
        s.target = nil;
        if (ctx->backend_data) drain(device_of(ctx));
    }
}

static hg_result metal_resize(hg_window* win, uint32_t w, uint32_t h) {
    HGMtlSurface* s = surface_of(win);
    if (!s) return HG_OK;
    set_drawable_size(s, w, h);
    s.backdrop = nil; /* recriados no tamanho novo no próximo uso */
    s.offscreen = nil;
    return HG_OK;
}

static id<MTLTexture> offscreen_target(HGMtlDevice* d, HGMtlSurface* s, uint32_t w, uint32_t h) {
    if (!w || !h) return nil;
    if (!s.offscreen || s.offscreen.width != w || s.offscreen.height != h) {
        MTLTextureDescriptor* td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:HG_MTL_FORMAT width:w
                                                                                     height:h mipmapped:NO];
        td.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
        td.storageMode = MTLStorageModePrivate;
        s.offscreen = [d.device newTextureWithDescriptor:td];
    }
    return s.offscreen;
}

static int window_visible(hg_window* win) {
    NSWindow* w = ((__bridge NSView*)win->hwnd).window;
    return w && (w.occlusionState & NSWindowOcclusionStateVisible);
}

static hg_result metal_begin_frame(hg_window* win, hg_color clear) {
    @autoreleasepool {
        HGMtlSurface* s = surface_of(win);
        s.drawable = nil;
        s.target = nil;
        s->clear = clear;
        s->cleared = 0;
        /* Oculta (outro Space, coberta, tela bloqueada, ainda não mostrada): nextDrawable pode
         * travar até 1 s. Desenha offscreen e avisa: quem anima espera por conta própria. */
        if (!window_visible(win)) {
            hg__window_set_occluded(win);
            s.target = offscreen_target(device_of(win->ctx), s, win->width, win->height);
            return HG_OK;
        }
        set_drawable_size(s, win->width, win->height);
        s.drawable = [s.layer nextDrawable];
        s.target = s.drawable.texture; /* nil (timeout): quadro vira no-op */
    }
    return HG_OK;
}

static MTLRenderPassDescriptor* pass_for(HGMtlSurface* s) {
    MTLRenderPassDescriptor* p = [MTLRenderPassDescriptor renderPassDescriptor];
    p.colorAttachments[0].texture = s.target;
    p.colorAttachments[0].storeAction = MTLStoreActionStore;
    if (s->cleared) {
        p.colorAttachments[0].loadAction = MTLLoadActionLoad;
    } else {
        p.colorAttachments[0].loadAction = MTLLoadActionClear;
        p.colorAttachments[0].clearColor = MTLClearColorMake(s->clear.r, s->clear.g, s->clear.b, s->clear.a);
        s->cleared = 1;
    }
    return p;
}

/* Garante o clear do quadro quando ninguém desenhou (end_frame / leitura). */
static void ensure_cleared(HGMtlSurface* s, id<MTLCommandBuffer> cb) {
    if (s->cleared) return;
    [[cb renderCommandEncoderWithDescriptor:pass_for(s)] endEncoding];
}

static hg_result metal_end_frame(hg_window* win, int vsync) {
    @autoreleasepool {
        HGMtlSurface* s = surface_of(win);
        if (!s.drawable) { s.target = nil; return HG_OK; } /* oculta ou pulado: sem present */
        if (vsync != s->vsync) {
            s->vsync = vsync;
            s.layer.displaySyncEnabled = vsync != 0;
        }
        id<MTLCommandBuffer> cb = [device_of(win->ctx).queue commandBuffer];
        ensure_cleared(s, cb);
        [cb presentDrawable:s.drawable];
        [cb commit];
        s.drawable = nil;
        s.target = nil;
    }
    return HG_OK;
}

/* Lê um retângulo BGRA8 do drawable atual (entre submit e end). */
static hg_result metal_read_region(hg_window* win, hg_region at, uint32_t* out) {
    @autoreleasepool {
        HGMtlSurface* s = surface_of(win);
        if (!s.target) return hg__fail(HG_ERR_DEVICE, "metal: sem quadro para ler");
        id<MTLTexture> tex = s.target;
        if (at.x + at.w > tex.width || at.y + at.h > tex.height) return hg__fail(HG_ERR_INVALID, "metal: leitura fora do quadro");
        HGMtlDevice* d = device_of(win->ctx);
        NSUInteger pitch = (NSUInteger)at.w * 4, bytes = pitch * at.h;
        id<MTLBuffer> buf = [d.device newBufferWithLength:bytes options:MTLResourceStorageModeShared];
        if (!buf) return hg__fail(HG_ERR_OOM, "metal: buffer de leitura falhou");
        id<MTLCommandBuffer> cb = [d.queue commandBuffer];
        ensure_cleared(s, cb);
        id<MTLBlitCommandEncoder> blit = [cb blitCommandEncoder];
        [blit copyFromTexture:tex sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(at.x, at.y, 0)
                   sourceSize:MTLSizeMake(at.w, at.h, 1) toBuffer:buf destinationOffset:0
          destinationBytesPerRow:pitch destinationBytesPerImage:bytes];
        [blit endEncoding];
        [cb commit];
        [cb waitUntilCompleted];
        memcpy(out, buf.contents, bytes);
    }
    return HG_OK;
}

/* ---- Texturas de imagem -------------------------------------------------------------- */

/* Sobe `bytes` (RGBA8 compacto) para `tex` por blit na fila. */
static void upload_rgba(HGMtlDevice* d, id<MTLTexture> tex, const uint8_t* bytes) {
    NSUInteger w = tex.width, h = tex.height;
    id<MTLBuffer> staging = [d.device newBufferWithBytes:bytes length:w * h * 4 options:MTLResourceStorageModeShared];
    id<MTLCommandBuffer> cb = [d.queue commandBuffer];
    id<MTLBlitCommandEncoder> blit = [cb blitCommandEncoder];
    [blit copyFromBuffer:staging sourceOffset:0 sourceBytesPerRow:w * 4 sourceBytesPerImage:w * h * 4
              sourceSize:MTLSizeMake(w, h, 1) toTexture:tex destinationSlice:0 destinationLevel:0
       destinationOrigin:MTLOriginMake(0, 0, 0)];
    [blit endEncoding];
    [cb commit];
}

static hg_result metal_tex_create(hg_context* ctx, struct hg_image* img) {
    if (!img->pixels || !img->width || !img->height) return hg__fail(HG_ERR_INVALID, "metal: imagem sem pixels");
    @autoreleasepool {
        HGMtlDevice* d = device_of(ctx);
        MTLTextureDescriptor* td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                                                                      width:img->width
                                                                                     height:img->height
                                                                                  mipmapped:NO];
        td.usage = MTLTextureUsageShaderRead;
        td.storageMode = MTLStorageModePrivate;
        id<MTLTexture> tex = [d.device newTextureWithDescriptor:td];
        if (!tex) return hg__fail(HG_ERR_DEVICE, "metal: textura de imagem falhou");
        upload_rgba(d, tex, img->pixels);
        d->texture_bytes += (uint64_t)img->width * img->height * 4;
        img->gpu = (void*)CFBridgingRetain(tex);
    }
    return HG_OK;
}

static hg_result metal_tex_update(hg_context* ctx, struct hg_image* img) {
    if (!img->gpu || !img->pixels) return HG_OK;
    @autoreleasepool {
        upload_rgba(device_of(ctx), (__bridge id<MTLTexture>)img->gpu, img->pixels);
    }
    return HG_OK;
}

static void metal_tex_destroy(hg_context* ctx, struct hg_image* img) {
    if (!img->gpu) return;
    @autoreleasepool {
        id<MTLTexture> tex = CFBridgingRelease(img->gpu); /* o Metal segura enquanto a GPU usa */
        img->gpu = NULL;
        HGMtlDevice* d = ctx->backend_data ? device_of(ctx) : nil;
        if (d) d->texture_bytes -= (uint64_t)tex.width * tex.height * 4;
    }
}

/* ---- Shaders do usuário ----------------------------------------------------------------- */

static hg_result metal_shader_prepare(hg_context* ctx, struct hg_shader* sh) {
    if (!sh->msl) return hg__shader_set_error(sh, "metal: shader sem fonte MSL");
    @autoreleasepool {
        HGMtlDevice* d = device_of(ctx);
        NSError* err = nil;
        NSString* src = [NSString stringWithUTF8String:sh->msl];
        id<MTLLibrary> lib = src ? [d.device newLibraryWithSource:src options:nil error:&err] : nil;
        if (!lib) {
            NSString* msg = [@"metal: " stringByAppendingString:err.localizedDescription ?: @"MSL inválido"];
            return hg__shader_set_error(sh, msg.UTF8String);
        }
        id<MTLRenderPipelineState> pipe = make_pipeline(d.device, lib, @"vs_main", @"ps_main", &err);
        if (!pipe) {
            NSString* msg = [@"metal: " stringByAppendingString:err.localizedDescription ?: @"sem vs_main/ps_main"];
            return hg__shader_set_error(sh, msg.UTF8String);
        }
        sh->gpu = (void*)CFBridgingRetain(pipe);
    }
    return HG_OK;
}

static void metal_shader_release(hg_context* ctx, struct hg_shader* sh) {
    (void)ctx;
    if (sh->gpu) CFBridgingRelease(sh->gpu);
    sh->gpu = NULL;
}

static id<MTLTexture> empty_texture(HGMtlDevice* d) {
    if (!d.empty) {
        MTLTextureDescriptor* td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:HG_MTL_FORMAT width:1
                                                                                     height:1 mipmapped:NO];
        td.usage = MTLTextureUsageShaderRead;
        td.storageMode = MTLStorageModeShared;
        id<MTLTexture> t = [d.device newTextureWithDescriptor:td];
        const uint32_t zero = 0;
        [t replaceRegion:MTLRegionMake2D(0, 0, 1, 1) mipmapLevel:0 withBytes:&zero bytesPerRow:4];
        d.empty = t;
    }
    return d.empty;
}

/* Copia o retângulo do shader + margem do drawable para o backdrop. NO = nada a copiar. */
static BOOL capture_backdrop(HGMtlDevice* d, HGMtlSurface* s, id<MTLCommandBuffer> cb, const hg_rect* r) {
    id<MTLTexture> frame = s.target;
    uint32_t w = (uint32_t)frame.width, h = (uint32_t)frame.height;
    float fx0 = floorf(r->x - HG_BACKDROP_MARGIN), fy0 = floorf(r->y - HG_BACKDROP_MARGIN);
    float fx1 = ceilf(r->x + r->w + HG_BACKDROP_MARGIN), fy1 = ceilf(r->y + r->h + HG_BACKDROP_MARGIN);
    uint32_t x0 = fx0 > 0 ? (fx0 < w ? (uint32_t)fx0 : w) : 0, y0 = fy0 > 0 ? (fy0 < h ? (uint32_t)fy0 : h) : 0;
    uint32_t x1 = fx1 > 0 ? (fx1 < w ? (uint32_t)fx1 : w) : 0, y1 = fy1 > 0 ? (fy1 < h ? (uint32_t)fy1 : h) : 0;
    if (x0 >= x1 || y0 >= y1) return NO;
    if (!s.backdrop || s.backdrop.width != w || s.backdrop.height != h) {
        MTLTextureDescriptor* td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:HG_MTL_FORMAT width:w
                                                                                     height:h mipmapped:NO];
        td.usage = MTLTextureUsageShaderRead;
        td.storageMode = MTLStorageModePrivate;
        s.backdrop = [d.device newTextureWithDescriptor:td];
        if (!s.backdrop) return NO;
    }
    id<MTLBlitCommandEncoder> blit = [cb blitCommandEncoder];
    [blit copyFromTexture:frame sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(x0, y0, 0)
               sourceSize:MTLSizeMake(x1 - x0, y1 - y0, 1) toTexture:s.backdrop destinationSlice:0
         destinationLevel:0 destinationOrigin:MTLOriginMake(x0, y0, 0)];
    [blit endEncoding];
    return YES;
}

/* ---- Glyphs ---------------------------------------------------------------------------- */

static hg_result upload_glyph(void* user, hg_rect at, const uint8_t* r8, uint32_t pitch) {
    HGMtlDevice* d = (__bridge HGMtlDevice*)user;
    uint32_t w = (uint32_t)at.w, h = (uint32_t)at.h;
    if (!w || !h) return HG_OK;
    uint32_t row = (w + 3u) & ~3u;
    size_t need = d->upload_len + (size_t)row * h;
    if (need > d->upload_cap_bytes) {
        size_t cap = d->upload_cap_bytes ? d->upload_cap_bytes : 65536;
        while (cap < need) cap *= 2;
        uint8_t* grown = realloc(d->upload_bytes, cap);
        if (!grown) return hg__fail(HG_ERR_OOM, "metal: sem memória para glyphs");
        d->upload_bytes = grown;
        d->upload_cap_bytes = cap;
    }
    if (d->upload_count == d->upload_cap) {
        uint32_t cap = d->upload_cap ? d->upload_cap * 2 : 64;
        glyph_upload* grown = realloc(d->uploads, sizeof *grown * cap);
        if (!grown) return hg__fail(HG_ERR_OOM, "metal: sem memória para glyphs");
        d->uploads = grown;
        d->upload_cap = cap;
    }
    for (uint32_t y = 0; y < h; y++) memcpy(d->upload_bytes + d->upload_len + (size_t)y * row, r8 + (size_t)y * pitch, w);
    d->uploads[d->upload_count++] = (glyph_upload){ (uint32_t)at.x, (uint32_t)at.y, w, h, d->upload_len, row };
    d->upload_len = need;
    return HG_OK;
}

static hg_result ensure_atlas(HGMtlDevice* d) {
    if (d.atlas) return HG_OK;
    uint32_t side = hg__glyph_atlas_size();
    MTLTextureDescriptor* td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR8Unorm width:side
                                                                                 height:side mipmapped:NO];
    td.usage = MTLTextureUsageShaderRead;
    td.storageMode = MTLStorageModePrivate;
    d.atlas = [d.device newTextureWithDescriptor:td];
    if (!d.atlas) return hg__fail(HG_ERR_DEVICE, "metal: atlas de glyphs falhou");
    d->texture_bytes += (uint64_t)side * side;
    return HG_OK;
}

/* Rasteriza o texto da draw list e grava os blits do atlas em `cb`. */
static hg_result prepare_glyphs(HGMtlDevice* d, HGMtlFrame* f, hg_context* ctx, const hg_draw_list* dl,
                                id<MTLCommandBuffer> cb, uint32_t* count) {
    *count = 0;
    if (!hg__draw_list_has_text(dl)) return HG_OK;
    hg_result r = ensure_atlas(d);
    d->upload_count = 0;
    d->upload_len = 0;
    if (r == HG_OK) r = hg__glyph_frame_collect(d->glyph_frame, ctx, dl, upload_glyph, (__bridge void*)d);
    if (r != HG_OK) return r;
    if (d->upload_count) {
        f.upload = grow(d.device, f.upload, d->upload_len, &d->buffer_bytes);
        if (!f.upload) return hg__fail(HG_ERR_OOM, "metal: buffer de upload falhou");
        memcpy(f.upload.contents, d->upload_bytes, d->upload_len);
        id<MTLBlitCommandEncoder> blit = [cb blitCommandEncoder];
        for (uint32_t i = 0; i < d->upload_count; i++) {
            const glyph_upload* u = &d->uploads[i];
            [blit copyFromBuffer:f.upload sourceOffset:u->offset sourceBytesPerRow:u->pitch
                 sourceBytesPerImage:(NSUInteger)u->pitch * u->h sourceSize:MTLSizeMake(u->w, u->h, 1)
                           toTexture:d.atlas destinationSlice:0 destinationLevel:0
                   destinationOrigin:MTLOriginMake(u->x, u->y, 0)];
        }
        [blit endEncoding];
    }
    const void* inst = hg__glyph_frame_instances(d->glyph_frame, count);
    if (*count) {
        size_t bytes = (size_t)*count * sizeof(hg_glyph_instance);
        f.glyphs = grow(d.device, f.glyphs, bytes, &d->buffer_bytes);
        if (!f.glyphs) return hg__fail(HG_ERR_OOM, "metal: buffer de glyphs falhou");
        memcpy(f.glyphs.contents, inst, bytes);
    }
    return HG_OK;
}

/* ---- Envio da draw list --------------------------------------------------------------- */

static hg_result upload_quads(HGMtlDevice* d, HGMtlFrame* f, const hg_draw_list* dl) {
    uint32_t n = hg_draw_list_quad_count(dl);
    if (!n) return HG_OK;
    if (n > d->quad_cap) {
        hg_quad* grown = realloc(d->quad_scratch, sizeof *grown * n);
        if (!grown) return hg__fail(HG_ERR_OOM, "metal: sem memória para quads");
        d->quad_scratch = grown;
        d->quad_cap = n;
    }
    hg__draw_list_copy_quads(dl, d->quad_scratch);
    f.quads = grow(d.device, f.quads, sizeof(hg_quad) * n, &d->buffer_bytes);
    if (!f.quads) return hg__fail(HG_ERR_OOM, "metal: buffer de quads falhou");
    memcpy(f.quads.contents, d->quad_scratch, sizeof(hg_quad) * n);
    return HG_OK;
}

static hg_result upload_images(HGMtlDevice* d, HGMtlFrame* f, const hg_draw_list* dl) {
    uint32_t n = hg__draw_list_image_count(dl);
    if (!n) return HG_OK;
    hg_result r = hg__draw_list_prepare_images(dl);
    if (r != HG_OK) return r;
    if (n > d->image_cap) {
        hg_image_draw* items = realloc(d->image_items, sizeof *items * n);
        if (items) d->image_items = items;
        hg_image** refs = realloc(d->image_refs, sizeof *refs * n);
        if (refs) d->image_refs = refs;
        if (!items || !refs) return hg__fail(HG_ERR_OOM, "metal: sem memória para imagens");
        d->image_cap = n;
    }
    hg__draw_list_copy_images(dl, d->image_items, d->image_refs);
    f.images = grow(d.device, f.images, sizeof(hg_image_draw) * n, &d->buffer_bytes);
    if (!f.images) return hg__fail(HG_ERR_OOM, "metal: buffer de imagens falhou");
    memcpy(f.images.contents, d->image_items, sizeof(hg_image_draw) * n);
    return HG_OK;
}

/* Scissor do lote recortado ao alvo; NO se vazio. */
static BOOL scissor_of(const hg_batch_view* b, uint32_t w, uint32_t h, MTLScissorRect* out) {
    if (!b->has_clip) { *out = (MTLScissorRect){ 0, 0, w, h }; return YES; }
    float fx0 = b->clip.x, fy0 = b->clip.y, fx1 = b->clip.x + b->clip.w, fy1 = b->clip.y + b->clip.h;
    uint32_t x0 = fx0 > 0 ? (fx0 < w ? (uint32_t)fx0 : w) : 0, y0 = fy0 > 0 ? (fy0 < h ? (uint32_t)fy0 : h) : 0;
    uint32_t x1 = fx1 > 0 ? (fx1 < w ? (uint32_t)fx1 : w) : 0, y1 = fy1 > 0 ? (fy1 < h ? (uint32_t)fy1 : h) : 0;
    if (x1 <= x0 || y1 <= y0) return NO;
    *out = (MTLScissorRect){ x0, y0, x1 - x0, y1 - y0 };
    return YES;
}

typedef struct globals { float viewport[2]; float atlas_size[2]; } globals;

static id<MTLRenderCommandEncoder> open_pass(HGMtlSurface* s, id<MTLCommandBuffer> cb, uint32_t w, uint32_t h,
                                             const globals* g) {
    id<MTLRenderCommandEncoder> enc = [cb renderCommandEncoderWithDescriptor:pass_for(s)];
    [enc setViewport:(MTLViewport){ 0, 0, w, h, 0, 1 }];
    [enc setVertexBytes:g length:sizeof *g atIndex:0];
    return enc;
}

static hg_result metal_submit(hg_window* win, const hg_draw_list* dl) {
    HGMtlSurface* s = surface_of(win);
    if (!s.target) return HG_OK; /* quadro pulado */
    hg_context* ctx = win->ctx;
    HGMtlDevice* d = device_of(ctx);
    hg_result r = HG_OK;
    @autoreleasepool {
        dispatch_semaphore_wait(d.inflight, DISPATCH_TIME_FOREVER);
        HGMtlFrame* f = d.frames[d->frame_slot++ % HG_MTL_FRAMES];
        id<MTLCommandBuffer> cb = [d.queue commandBuffer];
        dispatch_semaphore_t sem = d.inflight;
        [cb addCompletedHandler:^(id<MTLCommandBuffer> done) { dispatch_semaphore_signal(sem); }];

        uint32_t glyph_total = 0;
        r = prepare_glyphs(d, f, ctx, dl, cb, &glyph_total);
        if (r == HG_OK) r = upload_images(d, f, dl);
        if (r == HG_OK) r = upload_quads(d, f, dl);
        if (r != HG_OK) {
            [cb commit]; /* devolve o semáforo */
            return r;
        }

        id<MTLTexture> target = s.target;
        uint32_t w = (uint32_t)target.width, h = (uint32_t)target.height;
        float atlas = (float)hg__glyph_atlas_size();
        globals g = { { (float)w, (float)h }, { atlas, atlas } };
        hg_stats* stats = &ctx->stats;
        stats->draw_calls = 0;

        id<MTLRenderCommandEncoder> enc = open_pass(s, cb, w, h, &g);
        uint32_t quad_start = 0, image_start = 0, glyph_start = 0, i = 0;
        hg_batch_view view;
        for (const void* cur = hg__draw_list_next_batch(dl, NULL, &view); cur;
             cur = hg__draw_list_next_batch(dl, cur, &view), i++) {
            uint32_t quads = view.quad_count, images = view.image_count;
            uint32_t glyphs = hg__glyph_frame_batch_count(d->glyph_frame, i);
            MTLScissorRect sc;
            if (view.shader) { /* lote só de shader: camada própria */
                const hg_shader_draw* sd = view.shader_draw;
                if (!sd || !(sd->rect.w > 0) || !(sd->rect.h > 0) || !scissor_of(&view, w, h, &sc)) continue;
                hg_shader* sh = (hg_shader*)view.shader;
                if (hg__shader_gpu(sh) != HG_OK || !sh->gpu) continue; /* erro fica em sh->error */
                id<MTLTexture> backdrop = nil;
                if (sd->flags & HG_SHADER_BACKDROP) {
                    [enc endEncoding];
                    if (capture_backdrop(d, s, cb, &sd->rect)) backdrop = s.backdrop;
                    enc = open_pass(s, cb, w, h, &g);
                }
                float u[HG_SHADER_UNIFORM_FLOATS];
                hg__shader_uniforms(sd, (float)w, (float)h, 1.0f, u);
                [enc setRenderPipelineState:(__bridge id<MTLRenderPipelineState>)sh->gpu];
                [enc setScissorRect:sc];
                [enc setVertexBytes:u length:sizeof u atIndex:0];
                [enc setFragmentBytes:u length:sizeof u atIndex:0];
                id<MTLTexture> bt = backdrop ?: empty_texture(d);
                [enc setVertexTexture:bt atIndex:0];
                [enc setFragmentTexture:bt atIndex:0];
                [enc setVertexSamplerState:d.linear atIndex:0];
                [enc setFragmentSamplerState:d.linear atIndex:0];
                [enc drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
                [enc setVertexBytes:&g length:sizeof g atIndex:0]; /* pipelines fixos usam o slot 0 */
                stats->draw_calls++;
                continue;
            }
            if (quads + images + glyphs > 0 && scissor_of(&view, w, h, &sc)) {
                [enc setScissorRect:sc];
                if (quads) {
                    [enc setRenderPipelineState:d.quadPipe];
                    [enc setVertexBuffer:f.quads offset:(NSUInteger)quad_start * sizeof(hg_quad) atIndex:1];
                    [enc drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4 instanceCount:quads];
                    stats->draw_calls++;
                }
                if (images) {
                    [enc setRenderPipelineState:d.imagePipe];
                    /* Vizinhas com a mesma imagem viram um único draw instanciado. */
                    for (uint32_t a = image_start, end = image_start + images; a < end;) {
                        hg_image* img = d->image_refs[a];
                        uint32_t b = a + 1;
                        while (b < end && d->image_refs[b] == img) b++;
                        if (img->gpu) {
                            [enc setFragmentTexture:(__bridge id<MTLTexture>)img->gpu atIndex:0];
                            [enc setVertexBuffer:f.images offset:(NSUInteger)a * sizeof(hg_image_draw) atIndex:1];
                            [enc drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4
                                  instanceCount:b - a];
                            stats->draw_calls++;
                        }
                        a = b;
                    }
                }
                if (glyphs) {
                    [enc setRenderPipelineState:d.glyphPipe];
                    [enc setFragmentTexture:d.atlas atIndex:0];
                    [enc setVertexBuffer:f.glyphs offset:(NSUInteger)glyph_start * sizeof(hg_glyph_instance) atIndex:1];
                    [enc drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4 instanceCount:glyphs];
                    stats->draw_calls++;
                }
            }
            quad_start += quads;
            image_start += images;
            glyph_start += glyphs;
        }
        [enc endEncoding];
        [cb commit];
        stats->gpu_bytes = d->buffer_bytes + d->texture_bytes +
                           (s.backdrop ? (uint64_t)s.backdrop.width * s.backdrop.height * 4 : 0) +
                           (s.offscreen ? (uint64_t)s.offscreen.width * s.offscreen.height * 4 : 0);
    }
    return r;
}

const hg_backend_vtbl hg__metal_backend = {
    .kind = HG_BACKEND_METAL,
    .name = "Metal",
    .probe = metal_probe,
    .detect = metal_probe, /* barato: o device padrão já vem do sistema */
    .create = metal_create,
    .destroy = metal_destroy,
    .attach = metal_attach,
    .detach = metal_detach,
    .resize = metal_resize,
    .begin_frame = metal_begin_frame,
    .submit = metal_submit,
    .end_frame = metal_end_frame,
    .texture_create = metal_tex_create,
    .texture_destroy = metal_tex_destroy,
    .read_region = metal_read_region,
    .texture_update = metal_tex_update,
    .shader_prepare = metal_shader_prepare,
    .shader_release = metal_shader_release,
};
