/* shell_url.c — validação comum de hg_open_url (portável, testada em qualquer SO). */
#include "hgui_internal.h"

static int alpha(char c) { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z'); }

int hg__url_has_scheme(const char* url) {
    if (!url || !alpha(url[0])) return 0;
    int n = 1;
    for (; url[n] && url[n] != ':'; n++) {
        char c = url[n];
        if (!alpha(c) && !(c >= '0' && c <= '9') && c != '+' && c != '-' && c != '.') return 0;
    }
    /* Precisa de ':' e de pelo menos 2 caracteres antes (uma letra só é unidade do Windows).
     * "file:" fica de fora: abriria (ou executaria) um arquivo local; para isso há hg_reveal_path. */
    if (url[n] != ':' || n < 2) return 0;
    static const char file[] = "file";
    if (n == 4) {
        int same = 1;
        for (int i = 0; i < 4; i++) same &= (url[i] | 0x20) == file[i];
        if (same) return 0;
    }
    return 1;
}
