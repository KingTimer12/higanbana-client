/* drop.c — caminhos de arquivos arrastados do SO, comum às plataformas. A plataforma esvazia
 * a lista, acrescenta os caminhos (UTF-8) e enfileira o evento; o app lê com
 * hg_window_dropped_path logo depois de tirar o evento da fila. */
#include "window.h"
#include "error.h"
#include "hgui_internal.h"
#include <stdlib.h>
#include <string.h>

void hg__drop_clear(hg_window* win) {
    win->drop.len = 0;
    win->drop.count = 0;
}

static int grow(void** p, size_t* cap, size_t need, size_t elem) {
    if (need <= *cap) return 1;
    size_t n = *cap ? *cap : 64;
    while (n < need) n *= 2;
    void* q = realloc(*p, n * elem);
    if (!q) return 0;
    *p = q;
    *cap = n;
    return 1;
}

hg_result hg__drop_add(hg_window* win, const char* utf8, size_t len) {
    hg_drop_paths* d = &win->drop;
    size_t offs_cap = d->offs_cap;
    if (!grow((void**)&d->data, &d->cap, d->len + len + 1, 1) ||
        !grow((void**)&d->offs, &offs_cap, (size_t)d->count + 2, sizeof(size_t)))
        return hg__fail(HG_ERR_OOM, "drop: sem memória para os caminhos");
    d->offs_cap = (uint32_t)offs_cap;
    if (d->count == 0) d->offs[0] = 0;
    memcpy(d->data + d->len, utf8, len);
    d->len += len;
    d->data[d->len++] = 0;
    d->count++;
    d->offs[d->count] = d->len;
    return HG_OK;
}

void hg__drop_push(hg_window* win, hg_event_kind kind, float x, float y) {
    hg_event ev = { .kind = kind };
    ev.u.drop.x = x;
    ev.u.drop.y = y;
    ev.u.drop.count = kind == HG_EVENT_FILE_LEAVE ? 0 : win->drop.count;
    hg_queue_push(&win->events, &ev);
}

void hg__drop_free(hg_window* win) {
    free(win->drop.data);
    free(win->drop.offs);
    memset(&win->drop, 0, sizeof win->drop);
}

hg_result hg_window_dropped_path(const hg_window* win, uint32_t index, char* buf, size_t cap, size_t* out_len) {
    if (!win || !out_len || (!buf && cap)) return hg__fail(HG_ERR_INVALID, "hg_window_dropped_path: argumento nulo");
    *out_len = 0;
    const hg_drop_paths* d = &win->drop;
    if (index >= d->count) return hg__fail(HG_ERR_INVALID, "hg_window_dropped_path: índice fora");
    size_t start = d->offs[index], n = d->offs[index + 1] - start - 1; /* sem o '\0' */
    *out_len = n;
    if (n && cap >= n) memcpy(buf, d->data + start, n);
    return HG_OK;
}

hg_result hg__window_inject_file(hg_window* win, hg_event_kind kind, float x, float y,
                                 const char* const* paths_utf8, uint32_t count) {
    if (!win || (count && !paths_utf8)) return hg__fail(HG_ERR_INVALID, "inject_file: argumento nulo");
    if (kind != HG_EVENT_FILE_HOVER && kind != HG_EVENT_FILE_DROP && kind != HG_EVENT_FILE_LEAVE)
        return hg__fail(HG_ERR_INVALID, "inject_file: tipo de evento inválido");
    if (kind != HG_EVENT_FILE_LEAVE) {
        hg__drop_clear(win);
        for (uint32_t i = 0; i < count; i++) {
            if (!paths_utf8[i]) return hg__fail(HG_ERR_INVALID, "inject_file: caminho nulo");
            hg_result r = hg__drop_add(win, paths_utf8[i], strlen(paths_utf8[i]));
            if (r != HG_OK) return r;
        }
    }
    hg__drop_push(win, kind, x, y);
    return HG_OK;
}
