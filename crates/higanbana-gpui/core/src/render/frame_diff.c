/* frame_diff.c — assinatura das primitivas de cada quadro e a comparação entre dois quadros. */
#include "frame_diff.h"
#include "context.h"
#include "draw_list.h"
#include "image.h"
#include "shader.h"
#include "text.h"
#include <stdlib.h>
#include <string.h>

/* Quanto a comparação procura à frente por uma primitiva inserida ou removida. */
#define LOOKAHEAD 48
/* Dano acima desta fração da janela: mais barato desenhar tudo. */
#define FULL_ABOVE 0.6f
/* Margem que os shaders com backdrop leem em volta (backdrop_blur do prelúdio). */
#define BACKDROP_MARGIN 64.0f

typedef struct prim {
    uint64_t hash;
    hg_rect  box;
} prim;

typedef struct prims {
    prim*    items;
    uint32_t count, cap;
    uint32_t w, h;
    hg_color clear;
    int      failed; /* faltou memória: lista incompleta */
} prims;

struct hg_frame_diff {
    prims     shown, next;
    hg_damage last;      /* dano do quadro mostrado (o buffer de trás ainda não o tem) */
    int       last_full;
    hg_damage pending;
    int       pending_full;
    int       valid;
};

hg_frame_diff* hg__frame_diff_create(void) { return calloc(1, sizeof(hg_frame_diff)); }

void hg__frame_diff_destroy(hg_frame_diff* d) {
    if (!d) return;
    free(d->shown.items);
    free(d->next.items);
    free(d);
}

void hg__frame_diff_invalidate(hg_frame_diff* d) {
    if (d) d->valid = 0;
}

/* ---- assinatura ----------------------------------------------------------- */

static uint64_t mix(uint64_t h, uint64_t v) {
    h = (h ^ v) * 0x9e3779b97f4a7c15ull;
    return h ^ (h >> 29);
}

/* Structs só de floats/uint32 (sem buracos): 4 bytes por vez, em pares. */
static uint64_t mix_bytes(uint64_t h, const void* data, size_t bytes) {
    const unsigned char* p = data;
    for (; bytes >= 8; bytes -= 8, p += 8) {
        uint64_t v;
        memcpy(&v, p, 8);
        h = mix(h, v);
    }
    if (bytes) {
        uint64_t v = 0;
        memcpy(&v, p, bytes);
        h = mix(h, v);
    }
    return h;
}

static void push(prims* p, uint64_t hash, hg_rect box, const hg_batch* b) {
    if (b->has_clip) {
        hash = mix_bytes(hash, &b->clip, sizeof b->clip);
        float x0 = box.x > b->clip.x ? box.x : b->clip.x, y0 = box.y > b->clip.y ? box.y : b->clip.y;
        float x1 = box.x + box.w < b->clip.x + b->clip.w ? box.x + box.w : b->clip.x + b->clip.w;
        float y1 = box.y + box.h < b->clip.y + b->clip.h ? box.y + box.h : b->clip.y + b->clip.h;
        box = (hg_rect){ x0, y0, x1 - x0, y1 - y0 };
    }
    if (!(box.w > 0) || !(box.h > 0)) return; /* não pinta nada */
    if (p->count == p->cap) {
        uint32_t cap = p->cap ? p->cap * 2 : 256;
        prim* grown = realloc(p->items, sizeof *grown * cap);
        if (!grown) { p->failed = 1; return; }
        p->items = grown;
        p->cap = cap;
    }
    p->items[p->count++] = (prim){ hash, box };
}

static hg_rect grow(hg_rect r, float by) { return (hg_rect){ r.x - by, r.y - by, r.w + 2 * by, r.h + 2 * by }; }

static hg_rect rect_of(const float* xywh, float by) { return grow((hg_rect){ xywh[0], xywh[1], xywh[2], xywh[3] }, by); }

/* Ordem de pintura: por lote, quads, imagens e texto (ou o shader sozinho). */
static void collect(prims* p, hg_context* ctx, const hg_draw_list* dl, int boxes) {
    const hg_rect all = { 0, 0, (float)p->w, (float)p->h };
    for (const hg_batch* b = dl->first; b; b = b->next) {
        if (b->shader) {
            const hg_shader* sh = b->shader;
            uint64_t h = mix(mix(4, sh->serial), sh->error != NULL);
            push(p, mix_bytes(h, &b->shader_draw, sizeof b->shader_draw), rect_of(&b->shader_draw.rect.x, 1), b);
            continue;
        }
        for (const hg_quad_chunk* c = b->quads_first; c; c = c->next)
            for (uint32_t i = 0; i < c->count; i++) {
                const hg_quad* q = &c->items[i];
                /* quad.hlsl: com sombra, a geometria cresce 2×blur. */
                push(p, mix_bytes(1, q, sizeof *q), grow(q->rect, 1 + (q->shadow.a > 0 ? 2 * q->shadow_blur : 0)), b);
            }
        for (const hg_image_chunk* c = b->images_first; c; c = c->next)
            for (uint32_t i = 0; i < c->count; i++) {
                uint64_t h = mix(mix(2, c->images[i]->serial), c->images[i]->version);
                push(p, mix_bytes(h, &c->items[i], sizeof c->items[i]), grow(c->items[i].rect, 1), b);
            }
        for (const hg_text_run* t = b->texts_first; t; t = t->next) {
            uint64_t h = mix(3, t->font);
            const float f[8] = { t->size, t->x, t->y, t->max_width, t->color.r, t->color.g, t->color.b, t->color.a };
            h = mix_bytes(mix_bytes(h, f, sizeof f), t->text, sizeof(WCHAR) * t->len);
            hg_rect box = all;
            if (boxes && ctx->text) hg__text_bounds(ctx->text, t, ctx->frame_index, &box);
            push(p, h, box, b);
        }
    }
}

/* ---- comparação ----------------------------------------------------------- */

static void damage(hg_damage* out, const prims* p, uint32_t i, uint32_t n) {
    for (; n; n--, i++) hg__damage_add(out, p->items[i].box, (float)p->w, (float)p->h);
}

/* Anda pelas duas listas; ao divergir, procura o ponto mais próximo em que voltam a coincidir. */
static void compare(const prims* a, const prims* b, hg_damage* out) {
    uint32_t i = 0, j = 0;
    while (i < a->count && j < b->count) {
        if (a->items[i].hash == b->items[j].hash) { i++; j++; continue; }
        uint32_t gone = 0, born = 0;
        for (uint32_t d = 1; d <= LOOKAHEAD && !gone && !born; d++) {
            if (i + d < a->count && j + d < b->count && a->items[i + d].hash == b->items[j + d].hash) { gone = born = d; break; }
            if (j + d < b->count && a->items[i].hash == b->items[j + d].hash) born = d;
            else if (i + d < a->count && a->items[i + d].hash == b->items[j].hash) gone = d;
        }
        if (!gone && !born) gone = born = 1;
        damage(out, a, i, gone);
        damage(out, b, j, born);
        i += gone;
        j += born;
    }
    damage(out, a, i, a->count - i);
    damage(out, b, j, b->count - j);
}

/* Um shader que lê o que está atrás dele perto do dano: ele também muda, e copiar o alvo no
 * meio de um redesenho parcial pegaria pixels já prontos do quadro. */
static int backdrop_near(const hg_draw_list* dl, const hg_damage* dmg) {
    for (const hg_batch* b = dl->first; b; b = b->next) {
        if (!b->shader || !(b->shader_draw.flags & HG_SHADER_BACKDROP)) continue;
        hg_rect r = grow(b->shader_draw.rect, BACKDROP_MARGIN);
        if (hg__damage_hits(dmg, &r)) return 1;
    }
    return 0;
}

static int same_target(const prims* a, const prims* b) {
    return a->w == b->w && a->h == b->h && memcmp(&a->clear, &b->clear, sizeof a->clear) == 0;
}

hg_diff_kind hg__frame_diff_run(hg_frame_diff* d, hg_context* ctx, const hg_draw_list* dl, uint32_t w, uint32_t h,
                                hg_color clear, int partial, hg_damage* redraw, hg_damage* changed) {
    prims* n = &d->next;
    n->count = 0;
    n->failed = 0;
    n->w = w;
    n->h = h;
    n->clear = clear;
    collect(n, ctx, dl, partial);

    *redraw = *changed = d->pending = (hg_damage){ 0 };
    d->pending_full = 1;
    if (n->failed) { d->valid = 0; return HG_DIFF_FULL; }
    if (!d->valid || !same_target(&d->shown, n)) return HG_DIFF_FULL;

    int same = d->shown.count == n->count;
    for (uint32_t i = 0; same && i < n->count; i++) same = d->shown.items[i].hash == n->items[i].hash;
    if (same) return HG_DIFF_SAME;
    if (!partial) return HG_DIFF_FULL;

    compare(&d->shown, n, changed);
    if (changed->count == 0) {
        /* Só mudou o que está fora da janela: adota a lista nova sem desenhar. `last` fica como
         * está, porque sem present os buffers não trocam. */
        prims t = d->shown;
        d->shown = d->next;
        d->next = t;
        return HG_DIFF_SAME;
    }
    d->pending = *changed;
    d->pending_full = 0;
    *redraw = *changed;
    for (uint32_t i = 0; i < d->last.count; i++) hg__damage_add(redraw, d->last.rects[i], (float)w, (float)h);
    if (d->last_full || hg__damage_area(redraw) > FULL_ABOVE * (float)w * (float)h || backdrop_near(dl, redraw))
        return HG_DIFF_FULL;
    return HG_DIFF_PART;
}

void hg__frame_diff_commit(hg_frame_diff* d) {
    if (d->next.failed) return;
    prims t = d->shown;
    d->shown = d->next;
    d->next = t;
    d->last = d->pending;
    d->last_full = d->pending_full;
    d->valid = 1;
}
