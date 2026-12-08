/* system_win32.c — preferências do sistema (movimento reduzido, tema). */
#include "window.h"

int hg_system_reduce_motion(void) {
    BOOL on = TRUE;
    /* Falha na consulta = animações ligadas (o padrão do Windows). */
    if (!SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &on, 0)) return 0;
    return !on;
}

int hg_system_dark(void) {
    DWORD light = 1, size = sizeof light;
    /* Chave ausente (Windows antigo) ou ilegível = tema claro, o padrão. */
    LSTATUS r = RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                             L"AppsUseLightTheme", RRF_RT_REG_DWORD, NULL, &light, &size);
    return r == ERROR_SUCCESS && light == 0;
}
