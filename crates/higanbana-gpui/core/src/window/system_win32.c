/* system_win32.c — preferências do sistema (movimento reduzido, tema). */
#include "window.h"

int hg_system_reduce_motion(void) {
    BOOL on = TRUE;
    /* Falha na consulta = animações ligadas (o padrão do Windows). */
    if (!SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &on, 0)) return 0;
    return !on;
}
