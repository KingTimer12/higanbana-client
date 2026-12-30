/* gl_readback.c — leitura do back buffer antes do swap (testes e captura do quadro). */
#include "gl_internal.h"
#include "error.h"

hg_result gl_surface_read(gl_device* d, gl_surface* s, hg_region at, uint32_t* out) {
    hg_result r = gl_context_bind(&d->ctx, s->dc);
    if (r != HG_OK) return r;
    if (at.y + at.h > s->height) return hg__fail(HG_ERR_INVALID, "opengl: leitura fora da superfície");
    const gl_api* gl = &d->ctx.gl;
    gl->PixelStorei(GL_PACK_ALIGNMENT, 1);
    /* BGRA em memória = B no byte baixo. O GL tem origem embaixo: as linhas chegam ao contrário. */
    gl->ReadPixels((GLint)at.x, (GLint)(s->height - at.y - at.h), (GLsizei)at.w, (GLsizei)at.h, GL_BGRA, GL_UNSIGNED_BYTE, out);
    for (uint32_t top = 0, bottom = at.h - 1; top < bottom; top++, bottom--)
        for (uint32_t x = 0; x < at.w; x++) {
            uint32_t *a = &out[(size_t)top * at.w + x], *b = &out[(size_t)bottom * at.w + x], t = *a;
            *a = *b;
            *b = t;
        }
    return HG_OK;
}
