/* frame.c — começo/envio/fim de frame, roteado para o backend da janela. */
#include "window.h"
#include "draw_list.h"
#include "error.h"
#include "frame_diff.h"
#include "hgui_internal.h"
#include "text.h"

static hg_result begin(hg_window* win, hg_color clear) {
    win->occluded = 0;
    win->skip_frame = win->width == 0 || win->height == 0 || hg__window_minimized(win);
    if (win->skip_frame) return HG_OK;
    return win->ctx->backend->begin_frame(win, clear);
}

hg_result hg_frame_begin(hg_window* win, hg_color clear) {
    if (!win) return hg__fail(HG_ERR_INVALID, "hg_frame_begin: janela nula");
    hg__window_invalidate(win);
    if (win->ctx->text) win->ctx->text->shaped = 0;
    return begin(win, clear);
}

hg_result hg_frame_submit(hg_window* win, const hg_draw_list* dl) {
    if (!win || !dl) return hg__fail(HG_ERR_INVALID, "hg_frame_submit: argumento nulo");
    if (win->skip_frame) return HG_OK;
    win->ctx->stats.arena_bytes = hg_arena_capacity(&dl->arena);
    return win->ctx->backend->submit(win, dl);
}

hg_result hg_frame_end(hg_window* win, int vsync) {
    if (!win) return hg__fail(HG_ERR_INVALID, "hg_frame_end: janela nula");
    if (win->skip_frame) return HG_OK;
    hg_result r = win->ctx->backend->end_frame(win, vsync);
    win->ctx->frame_index++;
    hg__stats_frame_end(win->ctx);
    return r;
}

void hg__window_invalidate(hg_window* win) { hg__frame_diff_invalidate(win->diff); }

void hg__window_frame_free(hg_window* win) { hg__frame_diff_destroy(win->diff); }

void hg__window_on_submit(hg_window* win, void (*fn)(void* user, hg_window* win), void* user) {
    win->on_submit = fn;
    win->on_submit_user = user;
}

static hg_result read_region(hg_window* win, hg_region at, uint32_t* out) {
    if (!win || !out || !at.w || !at.h || at.x >= win->width || at.y >= win->height || at.w > win->width - at.x || at.h > win->height - at.y)
        return hg__fail(HG_ERR_INVALID, "leitura do quadro: fora da janela");
    if (win->skip_frame) return hg__fail(HG_ERR_UNAVAILABLE, "leitura do quadro: janela minimizada");
    return win->ctx->backend->read_region(win, at, out);
}

hg_result hg__window_read_pixel(hg_window* win, uint32_t x, uint32_t y, uint32_t* out_bgra) {
    return read_region(win, (hg_region){ x, y, 1, 1 }, out_bgra);
}

hg_result hg__window_read_all(hg_window* win, uint32_t* out_bgra, size_t pixels) {
    if (!win || pixels != (size_t)win->width * win->height) return hg__fail(HG_ERR_INVALID, "leitura do quadro: tamanho não bate");
    return read_region(win, (hg_region){ 0, 0, win->width, win->height }, out_bgra);
}

/* Desenha e apresenta; ctx->damage já diz se é parcial. */
static hg_result present(hg_window* win, hg_color clear, const hg_draw_list* dl, int vsync) {
    hg_result r = begin(win, clear);
    if (r != HG_OK) return r;
    r = hg_frame_submit(win, dl);
    if (win->on_submit) win->on_submit(win->on_submit_user, win);
    hg_result ended = hg_frame_end(win, vsync);
    return r != HG_OK ? r : ended;
}

hg_result hg_frame_draw(hg_window* win, hg_color clear, const hg_draw_list* dl, int vsync, float* drawn) {
    if (!win || !dl || !drawn) return hg__fail(HG_ERR_INVALID, "hg_frame_draw: argumento nulo");
    *drawn = 0;
    if (win->width == 0 || win->height == 0 || hg__window_minimized(win)) return HG_OK;
    hg_context* ctx = win->ctx;
    if (!win->diff && !(win->diff = hg__frame_diff_create())) return hg__fail(HG_ERR_OOM, "hg_frame_draw: sem memória");
    if (ctx->text) ctx->text->shaped = 0;
    hg_damage redraw, changed;
    hg_diff_kind kind = hg__frame_diff_run(win->diff, ctx, dl, win->width, win->height, clear, ctx->backend->partial, &redraw, &changed);
    if (kind == HG_DIFF_SAME) return HG_OK;

    uint64_t skipped = ctx->text ? ctx->text->skipped_glyphs : 0;
    ctx->damage = kind == HG_DIFF_PART ? &redraw : NULL;
    ctx->changed = kind == HG_DIFF_PART ? &changed : NULL;
    hg_result r = present(win, clear, dl, vsync);
    ctx->damage = ctx->changed = NULL;
    *drawn = kind == HG_DIFF_PART ? hg__damage_area(&redraw) / ((float)win->width * (float)win->height) : 1;
    /* Não chegou à tela, ou saiu com glyphs faltando: o próximo quadro começa do zero. */
    if (r == HG_OK && !win->occluded && (!ctx->text || ctx->text->skipped_glyphs == skipped)) hg__frame_diff_commit(win->diff);
    else hg__window_invalidate(win);
    return r;
}

int hg_window_occluded(const hg_window* win) { return win ? win->occluded : 0; }

void hg__window_set_occluded(hg_window* win) {
    if (win) win->occluded = 1;
}
