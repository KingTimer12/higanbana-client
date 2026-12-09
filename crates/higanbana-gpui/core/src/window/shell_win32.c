/* shell_win32.c — hg_open_url (ShellExecuteW) e hg_reveal_path (SHOpenFolderAndSelectItems). */
#include "hgui.h"
#include "hgui_internal.h"
#include "error.h"
#include <windows.h>
#include <shellapi.h>
#include <shlobj.h>
#include <stdlib.h>

static WCHAR* wide(const char* s) {
    int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, -1, NULL, 0);
    WCHAR* w = n > 0 ? malloc(sizeof(WCHAR) * (size_t)n) : NULL;
    if (w) MultiByteToWideChar(CP_UTF8, 0, s, -1, w, n);
    return w;
}

hg_result hg_open_url(const char* url_utf8) {
    if (!url_utf8) return hg__fail(HG_ERR_INVALID, "hg_open_url: argumento nulo");
    if (!hg__url_has_scheme(url_utf8)) return hg__fail(HG_ERR_INVALID, "hg_open_url: URL sem esquema");
    WCHAR* w = wide(url_utf8);
    if (!w) return hg__fail(HG_ERR_INVALID, "hg_open_url: UTF-8 inválido");
    /* COM pode ser preciso para alguns handlers de protocolo (a documentação pede). */
    HRESULT co = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    HINSTANCE r = ShellExecuteW(NULL, L"open", w, NULL, NULL, SW_SHOWNORMAL);
    if (SUCCEEDED(co)) CoUninitialize();
    free(w);
    return (INT_PTR)r > 32 ? HG_OK : hg__fail(HG_ERR_DEVICE, "hg_open_url: ShellExecuteW falhou");
}

hg_result hg_reveal_path(const char* path_utf8) {
    if (!path_utf8 || !path_utf8[0]) return hg__fail(HG_ERR_INVALID, "hg_reveal_path: argumento nulo");
    WCHAR* w = wide(path_utf8);
    if (!w) return hg__fail(HG_ERR_INVALID, "hg_reveal_path: UTF-8 inválido");
    if (GetFileAttributesW(w) == INVALID_FILE_ATTRIBUTES) {
        free(w);
        return hg__fail(HG_ERR_INVALID, "hg_reveal_path: caminho não existe");
    }
    HRESULT co = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    PIDLIST_ABSOLUTE pidl = NULL;
    HRESULT hr = SHParseDisplayName(w, NULL, &pidl, 0, NULL);
    if (SUCCEEDED(hr)) {
        hr = SHOpenFolderAndSelectItems(pidl, 0, NULL, 0);
        ILFree(pidl);
    }
    if (SUCCEEDED(co)) CoUninitialize();
    free(w);
    return SUCCEEDED(hr) ? HG_OK : hg__fail(HG_ERR_DEVICE, "hg_reveal_path: SHOpenFolderAndSelectItems falhou");
}
