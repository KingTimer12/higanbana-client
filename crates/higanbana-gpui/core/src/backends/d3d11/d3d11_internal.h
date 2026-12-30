/* d3d11_internal.h — tipos compartilhados entre os módulos do backend D3D11. */
#ifndef HG_D3D11_INTERNAL_H
#define HG_D3D11_INTERNAL_H
#define COBJMACROS
#include "window.h"
#include "glyph_frame.h"
#include <d3d11_1.h>
#include <d3dcompiler.h>
#include <dxgi1_2.h>

/* ---- loader: d3d11.dll carregada em runtime --------------------------- */
typedef HRESULT(WINAPI* hg_d3d11_create_device_fn)(IDXGIAdapter*, D3D_DRIVER_TYPE, HMODULE, UINT,
                                                   const D3D_FEATURE_LEVEL*, UINT, UINT, ID3D11Device**,
                                                   D3D_FEATURE_LEVEL*, ID3D11DeviceContext**);
typedef struct d3d11_loader {
    HMODULE                    lib;
    hg_d3d11_create_device_fn  create_device;
} d3d11_loader;

int  d3d11_loader_open(d3d11_loader* l);
void d3d11_loader_close(d3d11_loader* l);

/* d3dcompiler_47.dll: só carregada no 1º shader do usuário. */
typedef struct d3d11_compiler {
    HMODULE     lib;
    pD3DCompile compile;
} d3d11_compiler;

int  d3d11_compiler_open(d3d11_compiler* c);
void d3d11_compiler_close(d3d11_compiler* c);

/* ---- buffers: instance buffer dinâmico que só cresce ------------------ */
typedef struct d3d11_dynamic_buffer {
    ID3D11Buffer* buffer;
    UINT          capacity; /* bytes */
    UINT          bind;
} d3d11_dynamic_buffer;

hg_result d3d11_buffer_reserve(ID3D11Device* dev, d3d11_dynamic_buffer* b, UINT bytes);
void      d3d11_buffer_release(d3d11_dynamic_buffer* b);

/* ---- pipeline: shaders, input layout e estados fixos ------------------ */
typedef struct d3d11_pipeline {
    ID3D11VertexShader*      quad_vs;
    ID3D11PixelShader*       quad_ps;
    ID3D11InputLayout*       quad_layout;
    ID3D11BlendState*        blend;
    ID3D11RasterizerState*   raster;
    ID3D11Buffer*            globals; /* cbuffer: viewport */
} d3d11_pipeline;

hg_result d3d11_pipeline_create(ID3D11Device* dev, d3d11_pipeline* p);
void      d3d11_pipeline_release(d3d11_pipeline* p);

/* ---- glyphs: atlas R8 + pipeline + instâncias do frame ---------------- */
typedef struct d3d11_glyphs {
    ID3D11VertexShader*       vs;
    ID3D11PixelShader*        ps;
    ID3D11InputLayout*        layout;
    ID3D11SamplerState*       sampler;
    ID3D11Texture2D*          atlas;
    ID3D11ShaderResourceView* atlas_srv;
    d3d11_dynamic_buffer      instances_gpu;
    hg_glyph_frame            frame;
} d3d11_glyphs;

/* ---- imagens: pipeline + instâncias; texturas ficam em hg_image.gpu ---- */
typedef struct d3d11_images {
    ID3D11VertexShader*  vs;
    ID3D11PixelShader*   ps;
    ID3D11InputLayout*   layout;
    ID3D11SamplerState*  sampler;
    d3d11_dynamic_buffer instances;
    uint64_t             texture_bytes;
} d3d11_images;

/* ---- shaders do usuário: estado comum criado no 1º prepare -------------- */
typedef struct d3d11_user_shaders {
    d3d11_compiler            compiler;
    ID3D11Buffer*             uniforms;  /* b0: HG_SHADER_UNIFORM_BYTES, Map WRITE_DISCARD por desenho */
    ID3D11SamplerState*       sampler;   /* s2: linear, clamp */
    ID3D11Texture2D*          empty;     /* t1 quando não há backdrop: 1x1 transparente */
    ID3D11ShaderResourceView* empty_srv;
} d3d11_user_shaders;

struct hg_image;
struct hg_batch;
struct hg_shader;

/* ---- device: um por contexto ------------------------------------------ */
typedef struct d3d11_device {
    d3d11_loader         loader;
    ID3D11Device*        dev;
    ID3D11DeviceContext* imm;
    ID3D11DeviceContext1* imm1; /* ClearView */
    IDXGIFactory2*       factory;
    d3d11_pipeline       pipeline;
    d3d11_dynamic_buffer quads;
    d3d11_glyphs         glyphs;
    d3d11_images         images;
    d3d11_user_shaders   user_shaders;
} d3d11_device;

hg_result d3d11_texture_create(d3d11_device* d, struct hg_image* img);
hg_result d3d11_texture_update(d3d11_device* d, hg_image* img);
/* Imagem externa passa a mostrar `tex`/`srv` (AddRef; solta a anterior; tamanho da textura). */
hg_result d3d11_texture_wrap(d3d11_device* d, struct hg_image* img, ID3D11Texture2D* tex, ID3D11ShaderResourceView* srv);
void      d3d11_texture_destroy(d3d11_device* d, struct hg_image* img);
/* Garante texturas e sobe as instâncias de imagem do frame. */
hg_result d3d11_images_prepare(d3d11_device* d, const hg_draw_list* dl);
/* Desenha as imagens do lote a partir da instância `start`; devolve draw calls. */
UINT      d3d11_images_draw(d3d11_device* d, const struct hg_batch* b, UINT start);
void      d3d11_images_release(d3d11_images* p);

/* Rasteriza/coleta os glyphs do frame e sobe as instâncias (pipeline criado sob demanda). */
hg_result d3d11_glyphs_prepare(d3d11_device* d, hg_context* ctx, const hg_draw_list* dl);
void      d3d11_glyphs_bind(d3d11_device* d);
void      d3d11_glyphs_release(d3d11_glyphs* g);
/* Memória de GPU estimada: buffers dinâmicos + atlas (swapchains não contam). */
uint64_t  d3d11_gpu_bytes(const d3d11_device* d);

hg_result d3d11_device_create(d3d11_device* d, hg_backend_info* info);
void      d3d11_device_release(d3d11_device* d);

/* ---- backdrop: cópia do alvo para os shaders com HG_SHADER_BACKDROP ----- */
typedef struct d3d11_backdrop {
    ID3D11Texture2D*          tex; /* tamanho da superfície; criada no 1º uso */
    ID3D11ShaderResourceView* srv;
    UINT                      width, height;
} d3d11_backdrop;

/* ---- swapchain: uma por janela ---------------------------------------- */
typedef struct d3d11_surface {
    IDXGISwapChain1*        swapchain;
    ID3D11RenderTargetView* rtv;
    UINT                    width, height;
    d3d11_backdrop          backdrop;
} d3d11_surface;

hg_result d3d11_surface_create(d3d11_device* d, HWND hwnd, UINT w, UINT h, d3d11_surface* s);
hg_result d3d11_surface_resize(d3d11_device* d, d3d11_surface* s, UINT w, UINT h);
/* *occluded = 1 se o Present foi descartado (DXGI_STATUS_OCCLUDED). */
hg_result d3d11_surface_present(d3d11_surface* s, const struct hg_damage* changed, int vsync, int* occluded);
void      d3d11_surface_release(d3d11_surface* s);
/* Backbuffer inteiro (testes): `pixels` = largura * altura. */
hg_result d3d11_surface_read(d3d11_device* d, d3d11_surface* s, uint32_t* out, size_t pixels);
hg_result d3d11_surface_read_pixel(d3d11_device* d, d3d11_surface* s, UINT x, UINT y, uint32_t* out);

/* Margem copiada em volta do retângulo (backdrop_blur do prelúdio limita o raio a 64 px). */
#define D3D11_BACKDROP_MARGIN 64.0f
/* Copia `r` + margem (recortado à superfície) do alvo para a textura de backdrop e religa o RTV.
 * NULL = nada a copiar ou falha (o chamador usa a textura vazia). */
ID3D11ShaderResourceView* d3d11_backdrop_capture(d3d11_device* d, d3d11_surface* s, const hg_rect* r);
void      d3d11_backdrop_release(d3d11_backdrop* b);
/* Bytes da textura de backdrop (0 sem textura), para hg_stats.gpu_bytes. */
uint64_t  d3d11_backdrop_bytes(const d3d11_backdrop* b);

/* Compila o HLSL do shader (vs_main/ps_main) e cria sh->gpu; erro do compilador vai para sh->error. */
hg_result d3d11_user_shader_prepare(d3d11_device* d, struct hg_shader* sh);
void      d3d11_user_shader_release(struct hg_shader* sh);
/* Desenha o lote de shader; 1 = desenhou (o estado comum precisa ser religado), 0 = pulado. */
int       d3d11_user_shader_draw(d3d11_device* d, d3d11_surface* s, const struct hg_batch* b);
void      d3d11_user_shaders_release(d3d11_user_shaders* u);

struct hg_damage;
/* Limpa só os retângulos do quadro parcial. */
hg_result d3d11_clear_damage(d3d11_device* d, d3d11_surface* s, const struct hg_damage* dmg, const float color[4]);

/* ---- render: envia draw list ------------------------------------------ */
hg_result d3d11_render_draw_list(d3d11_device* d, hg_context* ctx, d3d11_surface* s, const hg_draw_list* dl);

#define D3D11_RELEASE(p) do { if (p) { IUnknown_Release((IUnknown*)(p)); (p) = NULL; } } while (0)
#endif
