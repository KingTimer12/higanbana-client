/* cursor.c — cursor do mouse por janela, aplicado em WM_SETCURSOR. */
#include "window.h"
#include "error.h"
#include <imm.h>

/* NULL = sem cursor (HG_CURSOR_NONE). */
static HCURSOR load(hg_cursor c);

static LPCWSTR system_id(hg_cursor c) {
    switch (c) {
    case HG_CURSOR_HAND:        return (LPCWSTR)IDC_HAND;
    case HG_CURSOR_IBEAM:       return (LPCWSTR)IDC_IBEAM;
    case HG_CURSOR_CROSSHAIR:   return (LPCWSTR)IDC_CROSS;
    case HG_CURSOR_NOT_ALLOWED: return (LPCWSTR)IDC_NO;
    case HG_CURSOR_RESIZE_EW:   return (LPCWSTR)IDC_SIZEWE;
    case HG_CURSOR_RESIZE_NS:   return (LPCWSTR)IDC_SIZENS;
    case HG_CURSOR_MOVE:        return (LPCWSTR)IDC_SIZEALL;
    case HG_CURSOR_WAIT:        return (LPCWSTR)IDC_WAIT;
    default:                    return (LPCWSTR)IDC_ARROW;
    }
}

static HCURSOR load(hg_cursor c) {
    return c == HG_CURSOR_NONE ? NULL : LoadCursorW(NULL, system_id(c));
}

hg_result hg_window_set_cursor(hg_window* win, hg_cursor cursor) {
    if (!win || (unsigned)cursor > HG_CURSOR_NONE) return hg__fail(HG_ERR_INVALID, "hg_window_set_cursor: argumento inválido");
    if (win->cursor == cursor) return HG_OK;
    win->cursor = cursor;
    /* Aplica já se o mouse está sobre a área cliente (WM_SETCURSOR só vem ao mover). */
    POINT p;
    RECT r;
    if (GetCursorPos(&p) && ScreenToClient(win->hwnd, &p) && GetClientRect(win->hwnd, &r) && PtInRect(&r, p))
        SetCursor(load(cursor));
    return HG_OK;
}

hg_cursor hg_window_cursor(const hg_window* win) { return win ? win->cursor : HG_CURSOR_ARROW; }

int hg__window_on_setcursor(hg_window* win, LPARAM lp) {
    if (LOWORD(lp) != HTCLIENT) return 0;
    SetCursor(load(win->cursor));
    return 1;
}

/* ---- Modo de entrada de texto (IME) ------------------------------------ */

void hg__window_apply_text_input(hg_window* win) {
    /* NULL + 0 desassocia o IME da janela; IACE_DEFAULT devolve o contexto padrão. */
    ImmAssociateContextEx(win->hwnd, NULL, win->text_input == HG_TEXT_INPUT_SECRET ? 0 : IACE_DEFAULT);
}

hg_result hg_window_set_text_input(hg_window* win, hg_text_input mode) {
    if (!win || (unsigned)mode > HG_TEXT_INPUT_SECRET) return hg__fail(HG_ERR_INVALID, "hg_window_set_text_input: argumento inválido");
    if (win->text_input == mode) return HG_OK;
    win->text_input = mode;
    hg__window_apply_text_input(win);
    return HG_OK;
}

hg_text_input hg_window_text_input(const hg_window* win) { return win ? win->text_input : HG_TEXT_INPUT_NORMAL; }
