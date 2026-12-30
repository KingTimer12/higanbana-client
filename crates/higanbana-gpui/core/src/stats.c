/* stats.c — métricas do contexto (tempo de frame, memória, draw calls). */
#include "context.h"
#include "text.h"
#include <string.h>
#ifdef _WIN32
#include "shape_cache.h"
#include <windows.h>
#else
#include <time.h>
#endif

/* Relógio monotônico: (ticks, ticks por segundo). */
static void now_ticks(long long* ticks, double* freq) {
#ifdef _WIN32
    LARGE_INTEGER now, f;
    QueryPerformanceCounter(&now);
    QueryPerformanceFrequency(&f);
    *ticks = now.QuadPart;
    *freq = (double)f.QuadPart;
#else
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    *ticks = (long long)ts.tv_sec * 1000000000LL + ts.tv_nsec;
    *freq = 1e9;
#endif
}

void hg__stats_frame_end(hg_context* ctx) {
    long long now;
    double freq;
    now_ticks(&now, &freq);
    if (ctx->last_frame_ticks)
        ctx->stats.frame_ms = (float)((double)(now - ctx->last_frame_ticks) * 1000.0 / freq);
    ctx->last_frame_ticks = now;
}

void hg_context_stats(const hg_context* ctx, hg_stats* out) {
    if (!out) return;
    if (!ctx) { memset(out, 0, sizeof *out); return; }
    *out = ctx->stats;
    out->atlas_entries = ctx->text ? hg__atlas_entry_count(ctx->text->atlas) : 0;
    out->image_ram_bytes = ctx->image_ram;
    out->shaped_texts = ctx->text ? ctx->text->shaped : 0;
#ifdef _WIN32
    out->shape_bytes = ctx->text ? hg__shape_cache_bytes(ctx->text->shapes) : 0;
#endif
}
