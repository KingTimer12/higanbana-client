/* shape_cache.h — textos já moldados pelo DirectWrite, reaproveitados entre frames.
 *
 * A UI redesenha os mesmos textos a cada frame e criar um IDWriteTextLayout custa muito mais que
 * emitir os glyphs. Cada entrada guarda os glyphs com posição relativa à origem do texto; a
 * chave é fonte, tamanho, largura e o texto UTF-16 inteiro (comparado, não só o hash). */
#ifndef HG_SHAPE_CACHE_H
#define HG_SHAPE_CACHE_H
#include "text.h"

/* Trecho com a mesma face. `font_face` é mantida viva por hg_text_system.faces. */
typedef struct hg_shape_seg {
    IDWriteFontFace* font_face;
    uint32_t         face;
    float            em;
    BOOL             sideways;
    UINT32           bidi;
} hg_shape_seg;

typedef struct hg_shape_glyph {
    float    x, y; /* relativo à origem do texto; y = linha de base */
    uint16_t index;
    uint16_t seg;
} hg_shape_glyph;

/* Texto moldado num bloco só de memória (segs, glyphs e texto vêm depois da struct). */
typedef struct hg_shaped {
    uint64_t        hash, used;
    hg_font_id      font;
    float           size, max_width;
    UINT32          len;
    uint32_t        seg_count, glyph_count;
    uint32_t        bytes;
    hg_shape_seg*   segs;
    hg_shape_glyph* glyphs;
    WCHAR*          text;
    hg_rect         ink; /* área que os glyphs podem pintar, relativa à origem (com folga) */
} hg_shaped;

typedef struct hg_shape_cache hg_shape_cache;

hg_shape_cache* hg__shape_cache_create(void);
void            hg__shape_cache_destroy(hg_shape_cache* c);
uint64_t        hg__shape_cache_bytes(const hg_shape_cache* c);
/* Esquece tudo (uma fonte nova pode mudar como os textos são moldados). */
void            hg__shape_cache_clear(hg_shape_cache* c);
/* Desligado, nada é achado nem guardado (medição). */
void            hg__shape_cache_enable(hg_shape_cache* c, int on);

/* Rascunho do texto que está sendo moldado. */
void      hg__shape_begin(hg_shape_cache* c);
hg_result hg__shape_seg(hg_shape_cache* c, const hg_shape_seg* seg);
hg_result hg__shape_glyph(hg_shape_cache* c, float x, float y, uint16_t index, float advance);

/* Chave de `run` (fonte, tamanho, largura e texto). */
uint64_t hg__shape_hash(const hg_text_run* run);
/* Texto já moldado; NULL = precisa moldar. */
const hg_shaped* hg__shape_find(hg_shape_cache* c, const hg_text_run* run, uint64_t frame);
/* Fecha o rascunho e o guarda. O ponteiro vale até a próxima chamada; NULL = sem memória. */
const hg_shaped* hg__shape_commit(hg_shape_cache* c, const hg_text_run* run, uint64_t frame);
#endif
