/* mac_stubs.c — o que no Windows depende de DXGI/WGL e não existe no macOS. */
#include "hgui.h"
#include "hgui_internal.h"
#include "error.h"

/* Só os backends do Windows usam (DLLs de sistema). */
int hg__detect_dll(const wchar_t* name) {
    (void)name;
    return 0;
}

/* O nome do adaptador vem do probe do próprio backend (MTLDevice.name). */
int hg__detect_adapter(hg_backend_info* info) {
    (void)info;
    return 0;
}

/* ---- Alvo de vídeo: OpenGL -> D3D11 só existe no Windows ---------------- */

hg_result hg_video_target_create(hg_context* ctx, hg_video_target** out) {
    (void)ctx;
    if (out) *out = NULL;
    return hg__fail(HG_ERR_UNAVAILABLE, "alvo de vídeo: só no backend D3D11 (Windows)");
}
hg_result hg_video_target_gl_init(hg_video_target* t) { (void)t; return hg__fail(HG_ERR_UNAVAILABLE, "alvo de vídeo indisponível"); }
void*     hg_video_target_gl_proc(hg_video_target* t, const char* name) { (void)t; (void)name; return NULL; }
hg_result hg_video_target_begin(hg_video_target* t, uint32_t width, uint32_t height, uint32_t* fbo) {
    (void)t; (void)width; (void)height; (void)fbo;
    return hg__fail(HG_ERR_UNAVAILABLE, "alvo de vídeo indisponível");
}
hg_result hg_video_target_end(hg_video_target* t) { (void)t; return hg__fail(HG_ERR_UNAVAILABLE, "alvo de vídeo indisponível"); }
void      hg_video_target_gl_release(hg_video_target* t) { (void)t; }
hg_result hg_video_target_image(hg_video_target* t, hg_image** out, int* fresh) {
    (void)t;
    if (out) *out = NULL;
    if (fresh) *fresh = 0;
    return hg__fail(HG_ERR_UNAVAILABLE, "alvo de vídeo indisponível");
}
void      hg_video_target_destroy(hg_video_target* t) { (void)t; }
