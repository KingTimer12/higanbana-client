/* shape_cache.c — tabela de endereçamento aberto com despejo por idade e teto de memória. */
#include "shape_cache.h"
#include "error.h"
#include <stdlib.h>
#include <string.h>

#define SLOTS     2048u /* potência de 2 */
#define MAX_ITEMS (SLOTS * 3 / 4)
#define MAX_BYTES (2u * 1024 * 1024)
#define OLD_AFTER 120u  /* frames sem uso: sai primeiro quando enche */

struct hg_shape_cache {
    hg_shaped*      slots[SLOTS];
    uint32_t        count;
    uint64_t        bytes;
    int             off;
    hg_shaped*      loose; /* moldado mas fora da tabela (cheia ou desligada) */
    /* rascunho */
    hg_shape_seg*   segs;
    uint32_t        seg_count, seg_cap;
    hg_shape_glyph* glyphs;
    uint32_t        glyph_count, glyph_cap;
    float           x0, y0, x1, y1; /* área pintável do rascunho */
};

hg_shape_cache* hg__shape_cache_create(void) { return calloc(1, sizeof(hg_shape_cache)); }

void hg__shape_cache_destroy(hg_shape_cache* c) {
    if (!c) return;
    for (uint32_t i = 0; i < SLOTS; i++) free(c->slots[i]);
    free(c->loose);
    free(c->segs);
    free(c->glyphs);
    free(c);
}

uint64_t hg__shape_cache_bytes(const hg_shape_cache* c) { return c ? c->bytes : 0; }

void hg__shape_cache_clear(hg_shape_cache* c) {
    for (uint32_t i = 0; i < SLOTS; i++) free(c->slots[i]);
    memset(c->slots, 0, sizeof c->slots);
    c->count = 0;
    c->bytes = 0;
}

void     hg__shape_cache_enable(hg_shape_cache* c, int on) { c->off = !on; }

/* ---- rascunho ------------------------------------------------------------- */

void hg__shape_begin(hg_shape_cache* c) {
    c->seg_count = c->glyph_count = 0;
    c->x0 = c->y0 = c->x1 = c->y1 = 0;
}

hg_result hg__shape_seg(hg_shape_cache* c, const hg_shape_seg* seg) {
    if (c->seg_count == UINT16_MAX) return hg__fail(HG_ERR_OOM, "texto: trechos demais");
    if (c->seg_count == c->seg_cap) {
        uint32_t cap = c->seg_cap ? c->seg_cap * 2 : 8;
        hg_shape_seg* grown = realloc(c->segs, sizeof *grown * cap);
        if (!grown) return hg__fail(HG_ERR_OOM, "texto: sem memória");
        c->segs = grown;
        c->seg_cap = cap;
    }
    c->segs[c->seg_count++] = *seg;
    return HG_OK;
}

hg_result hg__shape_glyph(hg_shape_cache* c, float x, float y, uint16_t index, float advance) {
    if (c->glyph_count == c->glyph_cap) {
        uint32_t cap = c->glyph_cap ? c->glyph_cap * 2 : 256;
        hg_shape_glyph* grown = realloc(c->glyphs, sizeof *grown * cap);
        if (!grown) return hg__fail(HG_ERR_OOM, "texto: sem memória");
        c->glyphs = grown;
        c->glyph_cap = cap;
    }
    /* Folga: um em para os lados, dois acima da linha de base e um abaixo cobrem acentos
     * empilhados, itálico e fontes de reserva mais altas. */
    float em = c->segs[c->seg_count - 1].em;
    int first = c->glyph_count == 0;
    if (first || x - em < c->x0) c->x0 = x - em;
    if (first || x + advance + em > c->x1) c->x1 = x + advance + em;
    if (first || y - 2 * em < c->y0) c->y0 = y - 2 * em;
    if (first || y + em > c->y1) c->y1 = y + em;
    c->glyphs[c->glyph_count++] = (hg_shape_glyph){ x, y, index, (uint16_t)(c->seg_count - 1) };
    return HG_OK;
}

/* ---- tabela --------------------------------------------------------------- */

static uint64_t mix(uint64_t h, uint64_t v) { return (h ^ v) * 0x100000001b3ull; }

static uint64_t bits_of(float f) {
    uint32_t b;
    memcpy(&b, &f, sizeof b);
    return b;
}

uint64_t hg__shape_hash(const hg_text_run* run) {
    uint64_t h = mix(0xcbf29ce484222325ull, run->font);
    h = mix(h, bits_of(run->size));
    h = mix(h, bits_of(run->max_width));
    for (UINT32 i = 0; i < run->len; i++) h = mix(h, run->text[i]);
    return h ^ (h >> 32); /* a tabela usa só os bits baixos */
}

static uint64_t key_of(const hg_text_run* run) { return run->hash ? run->hash : hg__shape_hash(run); }

static int same(const hg_shaped* e, uint64_t hash, const hg_text_run* run) {
    return e->hash == hash && e->font == run->font && e->size == run->size && e->max_width == run->max_width &&
           e->len == run->len && memcmp(e->text, run->text, sizeof(WCHAR) * run->len) == 0;
}

static void insert(hg_shape_cache* c, hg_shaped* e) {
    uint32_t i = (uint32_t)e->hash & (SLOTS - 1);
    while (c->slots[i]) i = (i + 1) & (SLOTS - 1);
    c->slots[i] = e;
    c->count++;
    c->bytes += e->bytes;
}

static int fits(const hg_shape_cache* c, uint32_t bytes) {
    return c->count < MAX_ITEMS && c->bytes + bytes <= MAX_BYTES;
}

/* Solta o que não é usado há mais de `age` frames. Endereçamento aberto não remove no lugar:
 * tira tudo da tabela e reinsere o que fica. */
static void sweep(hg_shape_cache* c, uint64_t frame, uint64_t age) {
    hg_shaped** keep = malloc(sizeof *keep * (c->count ? c->count : 1));
    if (!keep) return;
    uint32_t n = 0;
    for (uint32_t i = 0; i < SLOTS; i++) {
        hg_shaped* e = c->slots[i];
        if (!e) continue;
        if (e->used + age >= frame) keep[n++] = e; else free(e);
    }
    memset(c->slots, 0, sizeof c->slots);
    c->count = 0;
    c->bytes = 0;
    for (uint32_t k = 0; k < n; k++) insert(c, keep[k]);
    free(keep);
}

const hg_shaped* hg__shape_find(hg_shape_cache* c, const hg_text_run* run, uint64_t frame) {
    if (c->off) return NULL;
    uint64_t hash = key_of(run);
    for (uint32_t i = (uint32_t)hash & (SLOTS - 1); c->slots[i]; i = (i + 1) & (SLOTS - 1))
        if (same(c->slots[i], hash, run)) {
            c->slots[i]->used = frame;
            return c->slots[i];
        }
    return NULL;
}

const hg_shaped* hg__shape_commit(hg_shape_cache* c, const hg_text_run* run, uint64_t frame) {
    size_t segs = sizeof(hg_shape_seg) * c->seg_count, glyphs = sizeof(hg_shape_glyph) * c->glyph_count;
    size_t text = sizeof(WCHAR) * run->len, bytes = sizeof(hg_shaped) + segs + glyphs + text;
    hg_shaped* e = bytes <= UINT32_MAX ? malloc(bytes) : NULL;
    if (!e) return NULL;
    /* Alinhamento decrescente: segs (ponteiros), glyphs (floats), texto (16 bits). */
    char* p = (char*)(e + 1);
    *e = (hg_shaped){ key_of(run), frame, run->font, run->size, run->max_width, run->len, c->seg_count, c->glyph_count,
                      (uint32_t)bytes, (hg_shape_seg*)p, (hg_shape_glyph*)(p + segs), (WCHAR*)(p + segs + glyphs), { c->x0, c->y0, c->x1 - c->x0, c->y1 - c->y0 } };
    if (segs) memcpy(e->segs, c->segs, segs);
    if (glyphs) memcpy(e->glyphs, c->glyphs, glyphs);
    if (text) memcpy(e->text, run->text, text);

    if (!c->off && !fits(c, e->bytes)) sweep(c, frame, OLD_AFTER);
    if (!c->off && !fits(c, e->bytes)) sweep(c, frame, 0);
    if (!c->off && fits(c, e->bytes)) {
        insert(c, e);
        return e;
    }
    free(c->loose);
    c->loose = e;
    return e;
}
