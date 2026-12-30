/* frame_diff.h — o que mudou entre a draw list mostrada e a nova.
 *
 * Cada primitiva vira um hash e a caixa que ela pode pintar. Primitivas iguais na mesma ordem
 * dão os mesmos pixels; as que sobram (de um lado ou do outro) formam o dano. Sem dano o quadro
 * nem é enviado; com pouco dano, o backend que sabe redesenha só aqueles retângulos. */
#ifndef HG_FRAME_DIFF_H
#define HG_FRAME_DIFF_H
#include "hgui.h"

#define HG_DAMAGE_MAX 4

/* Retângulos em pixels inteiros, sem sobreposição. */
typedef struct hg_damage {
    hg_rect  rects[HG_DAMAGE_MAX];
    uint32_t count;
} hg_damage;

typedef enum hg_diff_kind {
    HG_DIFF_FULL = 0, /* desenhar tudo */
    HG_DIFF_PART,     /* só `redraw` */
    HG_DIFF_SAME      /* nada visível mudou */
} hg_diff_kind;

typedef struct hg_frame_diff hg_frame_diff;

hg_frame_diff* hg__frame_diff_create(void);
void           hg__frame_diff_destroy(hg_frame_diff* d);
/* O que está na tela não é mais conhecido: o próximo quadro é inteiro. */
void           hg__frame_diff_invalidate(hg_frame_diff* d);

/* Compara `dl` com o quadro mostrado. `partial` = o backend aceita dano, com buffers que guardam
 * o conteúdo de dois quadros atrás: `redraw` cobre este quadro e o anterior; `changed`, só este. */
hg_diff_kind   hg__frame_diff_run(hg_frame_diff* d, hg_context* ctx, const hg_draw_list* dl, uint32_t w, uint32_t h,
                                  hg_color clear, int partial, hg_damage* redraw, hg_damage* changed);
/* O quadro comparado por último foi apresentado: passa a ser o mostrado. */
void           hg__frame_diff_commit(hg_frame_diff* d);

/* Soma `r` (recortado a w×h e arredondado para fora), juntando o que se toca. */
void           hg__damage_add(hg_damage* dmg, hg_rect r, float w, float h);
/* 1 se `r` toca algum retângulo. */
int            hg__damage_hits(const hg_damage* dmg, const hg_rect* r);
float          hg__damage_area(const hg_damage* dmg);
#endif
