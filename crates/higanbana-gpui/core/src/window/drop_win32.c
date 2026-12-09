/* drop_win32.c — arquivos arrastados do Explorer. Com OLE: IDropTarget (hover, saída e soltura,
 * com a posição). Sem OLE (OleInitialize falhou, ex.: thread já em MTA): só WM_DROPFILES via
 * DragAcceptFiles, sem hover. Quando o IDropTarget está registrado o WM_DROPFILES não chega. */
#include "window.h"
#include "error.h"
#include <ole2.h>
#include <stdlib.h>

typedef struct drop_target {
    IDropTarget iface; /* primeiro campo: IDropTarget* == drop_target* */
    LONG        refs;
    hg_window*  win;   /* NULL depois do shutdown */
    int         accept; /* o arrasto atual traz arquivos */
} drop_target;

/* Caminho UTF-16 -> UTF-8 na lista da janela. */
static void add_wide(hg_window* win, const WCHAR* w) {
    int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, NULL, 0, NULL, NULL);
    if (n <= 1) return;
    char* s = malloc((size_t)n);
    if (!s) return;
    WideCharToMultiByte(CP_UTF8, 0, w, -1, s, n, NULL, NULL);
    hg__drop_add(win, s, (size_t)n - 1);
    free(s);
}

/* Lê todos os caminhos de um HDROP para a lista da janela; devolve a contagem. */
static uint32_t read_hdrop(hg_window* win, HDROP drop) {
    hg__drop_clear(win);
    UINT n = DragQueryFileW(drop, 0xFFFFFFFF, NULL, 0);
    for (UINT i = 0; i < n; i++) {
        UINT len = DragQueryFileW(drop, i, NULL, 0); /* sem o terminador */
        WCHAR* w = malloc(sizeof(WCHAR) * ((size_t)len + 1));
        if (!w) continue;
        if (DragQueryFileW(drop, i, w, len + 1)) add_wide(win, w);
        free(w);
    }
    return win->drop.count;
}

static uint32_t read_data(hg_window* win, IDataObject* data) {
    FORMATETC fmt = { CF_HDROP, NULL, DVASPECT_CONTENT, -1, TYMED_HGLOBAL };
    STGMEDIUM med;
    hg__drop_clear(win);
    if (!data || FAILED(data->lpVtbl->GetData(data, &fmt, &med))) return 0;
    HDROP drop = (HDROP)GlobalLock(med.hGlobal);
    uint32_t n = drop ? read_hdrop(win, drop) : 0;
    if (drop) GlobalUnlock(med.hGlobal);
    ReleaseStgMedium(&med);
    return n;
}

/* Ponto de tela (pixels físicos) -> cliente em pixels lógicos. */
static void to_client(hg_window* win, POINTL pt, float* x, float* y) {
    POINT p = { pt.x, pt.y };
    ScreenToClient(win->hwnd, &p);
    *x = (float)p.x / win->dpi_scale;
    *y = (float)p.y / win->dpi_scale;
}

static drop_target* self_of(IDropTarget* t) { return (drop_target*)t; }

static HRESULT STDMETHODCALLTYPE dt_query(IDropTarget* t, REFIID riid, void** out) {
    if (!out) return E_POINTER;
    if (IsEqualIID(riid, &IID_IUnknown) || IsEqualIID(riid, &IID_IDropTarget)) {
        *out = t;
        t->lpVtbl->AddRef(t);
        return S_OK;
    }
    *out = NULL;
    return E_NOINTERFACE;
}

static ULONG STDMETHODCALLTYPE dt_addref(IDropTarget* t) { return (ULONG)InterlockedIncrement(&self_of(t)->refs); }

static ULONG STDMETHODCALLTYPE dt_release(IDropTarget* t) {
    LONG n = InterlockedDecrement(&self_of(t)->refs);
    if (n == 0) free(self_of(t));
    return (ULONG)n;
}

static HRESULT STDMETHODCALLTYPE dt_enter(IDropTarget* t, IDataObject* data, DWORD keys, POINTL pt, DWORD* effect) {
    (void)keys;
    drop_target* s = self_of(t);
    s->accept = s->win && read_data(s->win, data) > 0;
    if (!s->accept) { *effect = DROPEFFECT_NONE; return S_OK; }
    float x, y;
    to_client(s->win, pt, &x, &y);
    hg__drop_push(s->win, HG_EVENT_FILE_HOVER, x, y);
    *effect = DROPEFFECT_COPY;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE dt_over(IDropTarget* t, DWORD keys, POINTL pt, DWORD* effect) {
    (void)keys;
    drop_target* s = self_of(t);
    if (!s->accept || !s->win) { *effect = DROPEFFECT_NONE; return S_OK; }
    float x, y;
    to_client(s->win, pt, &x, &y);
    hg__drop_push(s->win, HG_EVENT_FILE_HOVER, x, y); /* a fila funde hovers seguidos */
    *effect = DROPEFFECT_COPY;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE dt_leave(IDropTarget* t) {
    drop_target* s = self_of(t);
    if (s->accept && s->win) hg__drop_push(s->win, HG_EVENT_FILE_LEAVE, 0, 0);
    s->accept = 0;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE dt_drop(IDropTarget* t, IDataObject* data, DWORD keys, POINTL pt, DWORD* effect) {
    (void)keys;
    drop_target* s = self_of(t);
    s->accept = 0;
    if (!s->win || read_data(s->win, data) == 0) { *effect = DROPEFFECT_NONE; return S_OK; }
    float x, y;
    to_client(s->win, pt, &x, &y);
    hg__drop_push(s->win, HG_EVENT_FILE_DROP, x, y);
    *effect = DROPEFFECT_COPY;
    return S_OK;
}

static IDropTargetVtbl g_vtbl = { dt_query, dt_addref, dt_release, dt_enter, dt_over, dt_leave, dt_drop };

void hg__drop_register(hg_window* win) {
    DragAcceptFiles(win->hwnd, TRUE);
    if (!win->ole_init) {
        /* S_FALSE (já iniciado nesta thread) também pede um OleUninitialize. */
        HRESULT hr = OleInitialize(NULL);
        if (FAILED(hr)) return; /* fica só o WM_DROPFILES */
        win->ole_init = 1;
    }
    if (!win->drop_target) {
        drop_target* s = calloc(1, sizeof *s);
        if (!s) return;
        s->iface.lpVtbl = &g_vtbl;
        s->refs = 1; /* referência da janela */
        s->win = win;
        win->drop_target = s;
    }
    RegisterDragDrop(win->hwnd, &((drop_target*)win->drop_target)->iface);
}

void hg__drop_revoke(hg_window* win) {
    if (win->drop_target) RevokeDragDrop(win->hwnd);
    DragAcceptFiles(win->hwnd, FALSE);
}

void hg__drop_shutdown(hg_window* win) {
    drop_target* s = win->drop_target;
    if (s) {
        s->win = NULL; /* o OLE pode ainda segurar uma referência */
        s->iface.lpVtbl->Release(&s->iface);
        win->drop_target = NULL;
    }
    if (win->ole_init) {
        OleUninitialize();
        win->ole_init = 0;
    }
}

void hg__drop_wm_dropfiles(hg_window* win, HDROP drop) {
    POINT p = { 0, 0 };
    DragQueryPoint(drop, &p); /* cliente, pixels físicos */
    uint32_t n = read_hdrop(win, drop);
    DragFinish(drop);
    if (n) hg__drop_push(win, HG_EVENT_FILE_DROP, (float)p.x / win->dpi_scale, (float)p.y / win->dpi_scale);
}
