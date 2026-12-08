/* clipboard.c — área de transferência do Windows: texto (CF_UNICODETEXT) e HTML ("HTML Format",
 * com o cabeçalho CF_HTML de cf_html.c). Vários formatos entram numa única OpenClipboard. */
#include "hgui.h"
#include "hgui_internal.h"
#include "error.h"
#include <windows.h>
#include <string.h>

/* Janela só de mensagens: SetClipboardData exige um dono não nulo. */
static HWND g_owner;

static HWND owner(void) {
    if (!g_owner) g_owner = CreateWindowExW(0, L"STATIC", L"", 0, 0, 0, 0, 0, HWND_MESSAGE, NULL, NULL, NULL);
    return g_owner;
}

/* Outro processo pode estar segurando a área de transferência: tenta algumas vezes. */
static int open_clipboard(void) {
    for (int i = 0; i < 10; i++) {
        if (OpenClipboard(owner())) return 1;
        Sleep(2);
    }
    return 0;
}

static UINT html_format(void) {
    static UINT f;
    if (!f) f = RegisterClipboardFormatW(L"HTML Format");
    return f;
}

/* UTF-8 -> HGLOBAL com UTF-16 terminado em zero. */
static hg_result wide_global(const char* utf8, size_t len, HGLOBAL* out) {
    *out = NULL;
    if (len > 0x7fffffff) return hg__fail(HG_ERR_INVALID, "área de transferência: texto grande demais");
    int n = len ? MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, utf8, (int)len, NULL, 0) : 0;
    if (len && n <= 0) return hg__fail(HG_ERR_INVALID, "área de transferência: UTF-8 inválido");
    HGLOBAL mem = GlobalAlloc(GMEM_MOVEABLE, sizeof(WCHAR) * ((size_t)n + 1));
    if (!mem) return hg__fail(HG_ERR_OOM, "área de transferência: sem memória");
    WCHAR* w = GlobalLock(mem);
    if (n) MultiByteToWideChar(CP_UTF8, 0, utf8, (int)len, w, n);
    w[n] = 0;
    GlobalUnlock(mem);
    *out = mem;
    return HG_OK;
}

/* Fragmento UTF-8 -> HGLOBAL com o CF_HTML (UTF-8, terminado em zero). */
static hg_result html_global(const char* utf8, size_t len, HGLOBAL* out) {
    *out = NULL;
    if (len > 0x7fffffff) return hg__fail(HG_ERR_INVALID, "área de transferência: HTML grande demais");
    if (len && MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, utf8, (int)len, NULL, 0) <= 0)
        return hg__fail(HG_ERR_INVALID, "área de transferência: UTF-8 inválido");
    size_t total = hg__cf_html_build(utf8, len, NULL, 0);
    HGLOBAL mem = GlobalAlloc(GMEM_MOVEABLE, total + 1);
    if (!mem) return hg__fail(HG_ERR_OOM, "área de transferência: sem memória");
    char* p = GlobalLock(mem);
    hg__cf_html_build(utf8, len, p, total + 1);
    GlobalUnlock(mem);
    *out = mem;
    return HG_OK;
}

hg_result hg_clipboard_set(const hg_clipboard_item* items, uint32_t count) {
    if (!items && count) return hg__fail(HG_ERR_INVALID, "hg_clipboard_set: argumento nulo");
    /* Um de cada: o último vence. TSV vira o texto quando não há TEXT. */
    const hg_clipboard_item *text = NULL, *html = NULL, *tsv = NULL;
    for (uint32_t i = 0; i < count; i++) {
        const hg_clipboard_item* it = &items[i];
        if (!it->utf8 && it->len) return hg__fail(HG_ERR_INVALID, "hg_clipboard_set: item nulo");
        if (it->format == HG_CLIPBOARD_TEXT) text = it;
        else if (it->format == HG_CLIPBOARD_HTML) html = it;
        else if (it->format == HG_CLIPBOARD_TSV) tsv = it;
        else return hg__fail(HG_ERR_INVALID, "hg_clipboard_set: formato desconhecido");
    }
    if (!text) text = tsv;
    /* Tudo alocado antes de abrir: a área de transferência fica presa o mínimo possível. */
    HGLOBAL wtext = NULL, whtml = NULL;
    hg_result r = text ? wide_global(text->utf8, text->len, &wtext) : HG_OK;
    if (r == HG_OK && html) r = html_global(html->utf8, html->len, &whtml);
    if (r != HG_OK) {
        if (wtext) GlobalFree(wtext);
        return r;
    }
    if (!open_clipboard()) {
        if (wtext) GlobalFree(wtext);
        if (whtml) GlobalFree(whtml);
        return hg__fail(HG_ERR_DEVICE, "hg_clipboard_set: OpenClipboard falhou");
    }
    EmptyClipboard();
    int ok = 1;
    if (wtext) {
        if (SetClipboardData(CF_UNICODETEXT, wtext)) wtext = NULL; /* o sistema é dono */
        else ok = 0;
    }
    if (whtml) {
        if (SetClipboardData(html_format(), whtml)) whtml = NULL;
        else ok = 0;
    }
    CloseClipboard();
    if (wtext) GlobalFree(wtext);
    if (whtml) GlobalFree(whtml);
    return ok ? HG_OK : hg__fail(HG_ERR_DEVICE, "hg_clipboard_set: SetClipboardData falhou");
}

hg_result hg_clipboard_set_text(const char* utf8, size_t len) {
    if (!utf8 && len) return hg__fail(HG_ERR_INVALID, "hg_clipboard_set_text: argumento nulo");
    hg_clipboard_item it = { HG_CLIPBOARD_TEXT, utf8, len };
    return hg_clipboard_set(&it, 1);
}

static hg_result get_unicode(char* out, size_t cap, size_t* out_len) {
    if (!IsClipboardFormatAvailable(CF_UNICODETEXT)) return HG_OK;
    if (!open_clipboard()) return hg__fail(HG_ERR_DEVICE, "hg_clipboard_get: OpenClipboard falhou");
    hg_result r = HG_OK;
    HANDLE h = GetClipboardData(CF_UNICODETEXT);
    const WCHAR* w = h ? GlobalLock(h) : NULL;
    if (w) {
        int need = WideCharToMultiByte(CP_UTF8, 0, w, -1, NULL, 0, NULL, NULL);
        size_t len = need > 0 ? (size_t)need - 1 : 0;
        *out_len = len;
        if (out && cap >= len && len) WideCharToMultiByte(CP_UTF8, 0, w, -1, out, (int)len, NULL, NULL);
        GlobalUnlock(h);
    } else if (h) {
        r = hg__fail(HG_ERR_DEVICE, "hg_clipboard_get: GlobalLock falhou");
    }
    CloseClipboard();
    return r;
}

static hg_result get_html(char* out, size_t cap, size_t* out_len) {
    UINT fmt = html_format();
    if (!fmt || !IsClipboardFormatAvailable(fmt)) return HG_OK;
    if (!open_clipboard()) return hg__fail(HG_ERR_DEVICE, "hg_clipboard_get: OpenClipboard falhou");
    hg_result r = HG_OK;
    HANDLE h = GetClipboardData(fmt);
    const char* p = h ? GlobalLock(h) : NULL;
    if (p) {
        /* GlobalSize pode passar do texto (arredonda): o fim real é o primeiro '\0'. */
        size_t size = GlobalSize(h), n = 0;
        while (n < size && p[n]) n++;
        size_t s, e;
        if (hg__cf_html_fragment(p, n, &s, &e)) {
            *out_len = e - s;
            if (out && cap >= e - s && e > s) memcpy(out, p + s, e - s);
        }
        GlobalUnlock(h);
    } else if (h) {
        r = hg__fail(HG_ERR_DEVICE, "hg_clipboard_get: GlobalLock falhou");
    }
    CloseClipboard();
    return r;
}

hg_result hg_clipboard_get(hg_clipboard_format format, char* out, size_t cap, size_t* out_len) {
    if (!out_len || (!out && cap)) return hg__fail(HG_ERR_INVALID, "hg_clipboard_get: argumento nulo");
    *out_len = 0;
    switch (format) {
    case HG_CLIPBOARD_TEXT: return get_unicode(out, cap, out_len);
    case HG_CLIPBOARD_HTML: return get_html(out, cap, out_len);
    case HG_CLIPBOARD_TSV: return HG_OK; /* sem formato padrão no Windows (ver hgui.h) */
    default: return hg__fail(HG_ERR_INVALID, "hg_clipboard_get: formato desconhecido");
    }
}

hg_result hg_clipboard_get_text(char* out, size_t cap, size_t* out_len) {
    if (!out_len) return hg__fail(HG_ERR_INVALID, "hg_clipboard_get_text: argumento nulo");
    *out_len = 0;
    return get_unicode(out, cap, out_len);
}
