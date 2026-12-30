/* d3d11_render.c — sobe todos os quads num único Map e desenha um lote por clip. */
#include "d3d11_internal.h"
#include "draw_list.h"
#include "error.h"
#include "frame_diff.h"
#include "text.h"
#include <string.h>

static hg_result upload_quads(d3d11_device* d, const hg_draw_list* dl) {
    UINT bytes = dl->quad_count * (UINT)sizeof(hg_quad);
    hg_result r = d3d11_buffer_reserve(d->dev, &d->quads, bytes);
    if (r != HG_OK) return r;
    D3D11_MAPPED_SUBRESOURCE map;
    if (FAILED(ID3D11DeviceContext_Map(d->imm, (ID3D11Resource*)d->quads.buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, &map)))
        return hg__fail(HG_ERR_DEVICE, "d3d11: Map do instance buffer falhou");
    hg_quad* dst = map.pData;
    for (const hg_batch* b = dl->first; b; b = b->next)
        for (const hg_quad_chunk* c = b->quads_first; c; c = c->next) {
            memcpy(dst, c->items, sizeof(hg_quad) * c->count);
            dst += c->count;
        }
    ID3D11DeviceContext_Unmap(d->imm, (ID3D11Resource*)d->quads.buffer, 0);
    return HG_OK;
}

static void upload_globals(d3d11_device* d, const d3d11_surface* s) {
    D3D11_MAPPED_SUBRESOURCE map;
    if (FAILED(ID3D11DeviceContext_Map(d->imm, (ID3D11Resource*)d->pipeline.globals, 0, D3D11_MAP_WRITE_DISCARD, 0, &map)))
        return;
    float* g = map.pData;
    g[0] = (float)s->width;
    g[1] = (float)s->height;
    g[2] = g[3] = (float)HG_GLYPH_ATLAS_SIZE;
    ID3D11DeviceContext_Unmap(d->imm, (ID3D11Resource*)d->pipeline.globals, 0);
}

/* Estado comum a quads e glyphs: definido uma vez por submit. */
static void bind_common(d3d11_device* d, const d3d11_surface* s) {
    ID3D11DeviceContext* c = d->imm;
    const d3d11_pipeline* p = &d->pipeline;
    D3D11_VIEWPORT vp = { 0, 0, (FLOAT)s->width, (FLOAT)s->height, 0, 1 };
    ID3D11DeviceContext_IASetPrimitiveTopology(c, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
    ID3D11DeviceContext_VSSetConstantBuffers(c, 0, 1, &p->globals);
    ID3D11DeviceContext_RSSetState(c, p->raster);
    ID3D11DeviceContext_RSSetViewports(c, 1, &vp);
    ID3D11DeviceContext_OMSetBlendState(c, p->blend, NULL, 0xffffffff);
}

static void bind_quad_pipeline(d3d11_device* d) {
    ID3D11DeviceContext* c = d->imm;
    const d3d11_pipeline* p = &d->pipeline;
    UINT stride = sizeof(hg_quad), offset = 0;
    ID3D11DeviceContext_IASetInputLayout(c, p->quad_layout);
    ID3D11DeviceContext_IASetVertexBuffers(c, 0, 1, &d->quads.buffer, &stride, &offset);
    ID3D11DeviceContext_VSSetShader(c, p->quad_vs, NULL, 0);
    ID3D11DeviceContext_PSSetShader(c, p->quad_ps, NULL, 0);
}

static D3D11_RECT rect_px(const hg_rect* r) {
    return (D3D11_RECT){ (LONG)r->x, (LONG)r->y, (LONG)(r->x + r->w), (LONG)(r->y + r->h) };
}

/* Recorte do lote dentro de `area`; 0 = vazio. */
static int scissor_for(const hg_batch* b, D3D11_RECT area, D3D11_RECT* out) {
    if (b->has_clip) {
        D3D11_RECT c = rect_px(&b->clip);
        area.left = max(area.left, c.left);
        area.top = max(area.top, c.top);
        area.right = min(area.right, c.right);
        area.bottom = min(area.bottom, c.bottom);
    }
    *out = area;
    return area.left < area.right && area.top < area.bottom;
}

hg_result d3d11_clear_damage(d3d11_device* d, d3d11_surface* s, const hg_damage* dmg, const float color[4]) {
    if (dmg->count == 0) return HG_OK; /* ClearView sem retângulos limparia tudo */
    D3D11_RECT rects[HG_DAMAGE_MAX];
    for (uint32_t i = 0; i < dmg->count; i++) rects[i] = rect_px(&dmg->rects[i]);
    ID3D11DeviceContext1_ClearView(d->imm1, (ID3D11View*)s->rtv, color, rects, dmg->count);
    return HG_OK;
}

static int shader_inside(const hg_batch* b, const D3D11_RECT* sc) {
    const hg_rect* r = &b->shader_draw.rect;
    return r->x < (float)sc->right && r->x + r->w > (float)sc->left && r->y < (float)sc->bottom && r->y + r->h > (float)sc->top;
}

/* Desenha a lista inteira recortada a `area`. Por lote: quads, imagens, texto por cima. */
static UINT draw_area(d3d11_device* d, d3d11_surface* s, const hg_draw_list* dl, D3D11_RECT area) {
    UINT quad_start = 0, image_start = 0, glyph_start = 0, i = 0, calls = 0;
    for (const hg_batch* b = dl->first; b; b = b->next, i++) {
        D3D11_RECT sc;
        int visible = scissor_for(b, area, &sc);
        if (b->shader) { /* lote só de shader: camada própria */
            if (!visible || !shader_inside(b, &sc)) continue;
            ID3D11DeviceContext_RSSetScissorRects(d->imm, 1, &sc);
            if (d3d11_user_shader_draw(d, s, b)) {
                calls++;
                bind_common(d, s);
            }
            continue;
        }
        UINT glyphs = d->glyphs.frame.count ? d->glyphs.frame.batch_counts[i] : 0;
        if (visible && (b->quad_count || b->image_count || glyphs)) {
            ID3D11DeviceContext_RSSetScissorRects(d->imm, 1, &sc);
            if (b->quad_count) {
                bind_quad_pipeline(d);
                ID3D11DeviceContext_DrawInstanced(d->imm, 4, b->quad_count, 0, quad_start);
                calls++;
            }
            if (b->image_count) calls += d3d11_images_draw(d, b, image_start);
            if (glyphs) {
                d3d11_glyphs_bind(d);
                ID3D11DeviceContext_DrawInstanced(d->imm, 4, glyphs, 0, glyph_start);
                calls++;
            }
        }
        quad_start += b->quad_count;
        image_start += b->image_count;
        glyph_start += glyphs;
    }
    return calls;
}

hg_result d3d11_render_draw_list(d3d11_device* d, hg_context* ctx, d3d11_surface* s, const hg_draw_list* dl) {
    hg_result r = d3d11_glyphs_prepare(d, ctx, dl);
    if (r == HG_OK) r = d3d11_images_prepare(d, dl);
    if (r == HG_OK && dl->quad_count > 0) r = upload_quads(d, dl);
    if (r != HG_OK) return r;
    upload_globals(d, s);
    bind_common(d, s);
    ctx->stats.draw_calls = 0;
    const hg_damage* dmg = ctx->damage;
    if (!dmg) {
        ctx->stats.draw_calls = draw_area(d, s, dl, (D3D11_RECT){ 0, 0, (LONG)s->width, (LONG)s->height });
    } else {
        for (uint32_t i = 0; i < dmg->count; i++) ctx->stats.draw_calls += draw_area(d, s, dl, rect_px(&dmg->rects[i]));
    }
    ctx->stats.gpu_bytes = d3d11_gpu_bytes(d) + d3d11_backdrop_bytes(&s->backdrop);
    return HG_OK;
}
