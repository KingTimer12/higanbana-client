/* damage.c — conjunto pequeno de retângulos disjuntos (dois sobrepostos misturariam duas vezes). */
#include "frame_diff.h"
#include <math.h>

static int touch(const hg_rect* a, const hg_rect* b) {
    return a->x < b->x + b->w && b->x < a->x + a->w && a->y < b->y + b->h && b->y < a->y + a->h;
}

static hg_rect join(hg_rect a, hg_rect b) {
    float x0 = fminf(a.x, b.x), y0 = fminf(a.y, b.y);
    float x1 = fmaxf(a.x + a.w, b.x + b.w), y1 = fmaxf(a.y + a.h, b.y + b.h);
    return (hg_rect){ x0, y0, x1 - x0, y1 - y0 };
}

static float area(hg_rect r) { return r.w * r.h; }

static hg_rect remove_at(hg_damage* d, uint32_t i) {
    hg_rect r = d->rects[i];
    d->rects[i] = d->rects[--d->count];
    return r;
}

/* Junta `r` com tudo que toca; cada junção cresce e pode tocar outros. */
static hg_rect absorb(hg_damage* d, hg_rect r) {
    for (uint32_t i = 0; i < d->count;) {
        if (!touch(&d->rects[i], &r)) { i++; continue; }
        r = join(r, remove_at(d, i));
        i = 0;
    }
    return r;
}

void hg__damage_add(hg_damage* d, hg_rect r, float w, float h) {
    float x0 = fmaxf(floorf(r.x), 0), y0 = fmaxf(floorf(r.y), 0);
    float x1 = fminf(ceilf(r.x + r.w), w), y1 = fminf(ceilf(r.y + r.h), h);
    if (!(x1 > x0) || !(y1 > y0)) return;
    r = absorb(d, (hg_rect){ x0, y0, x1 - x0, y1 - y0 });
    while (d->count == HG_DAMAGE_MAX) {
        /* Cheio: junta com o que desperdiça menos área. */
        uint32_t best = 0;
        float cost = INFINITY;
        for (uint32_t i = 0; i < d->count; i++) {
            float c = area(join(r, d->rects[i])) - area(r) - area(d->rects[i]);
            if (c < cost) { cost = c; best = i; }
        }
        r = join(r, remove_at(d, best));
        r = absorb(d, r);
    }
    d->rects[d->count++] = r;
}

int hg__damage_hits(const hg_damage* d, const hg_rect* r) {
    for (uint32_t i = 0; i < d->count; i++)
        if (touch(&d->rects[i], r)) return 1;
    return 0;
}

float hg__damage_area(const hg_damage* d) {
    float a = 0;
    for (uint32_t i = 0; i < d->count; i++) a += area(d->rects[i]);
    return a;
}
