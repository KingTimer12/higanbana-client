/* text_coretext.c — sistema de texto do macOS (CoreText + CoreGraphics), mesma API e mesmo
 * contrato do DirectWrite no Windows: fontes por família/peso/itálico com fallback do sistema,
 * medição com quebra de linha, glyphs rasterizados em cobertura (R8) no atlas comum, e
 * posições de cursor em texto de uma linha.
 *
 * Nomes de família do Windows usados pelo app ("Segoe UI", "Consolas"...) viram os
 * equivalentes do macOS (ver k_aliases), para o mesmo código Rust funcionar nos dois. */
#include <CoreFoundation/CoreFoundation.h>
#include <CoreGraphics/CoreGraphics.h>
#include <CoreText/CoreText.h>
#include "text.h"
#include "context.h"
#include "draw_list.h"
#include "error.h"
#include <limits.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

#define HG_SUBPIXEL_STEPS 4
#define HG_NO_WRAP_WIDTH  1.0e6
#define HG_STACK_UNITS    512

typedef struct ct_font {
    CFStringRef         family;  /* já resolvida pelos aliases; NULL = fonte do sistema */
    float               weight;  /* 100..999 */
    int                 italic;
    CTFontDescriptorRef desc;    /* melhor face da família (resolvida sob demanda) */
    float               sizes[HG_FORMAT_CACHE];
    CTFontRef           fonts[HG_FORMAT_CACHE];
    uint32_t            next;    /* rodízio do cache */
} ct_font;

struct ct_shapes;

typedef struct ct_state {
    struct ct_shapes* shapes; /* textos já moldados (ver "Cache de texto moldado") */
    ct_font*     fonts;
    uint32_t     font_count, font_capacity;
    CFStringRef* faces; /* nomes PostScript vistos: id estável p/ chave do atlas */
    uint32_t     face_count, face_capacity;
    uint8_t*     scratch;
    size_t       scratch_size;
} ct_state;

static ct_state* state_of(hg_text_system* ts) { return ts->impl; }

/* ---- UTF-8 -> UTF-16 (estrito, como MB_ERR_INVALID_CHARS) ------------------ */

hg_result hg__utf8_to_utf16(const char* utf8, size_t len, WCHAR* out, int out_cap, int* out_len) {
    if (len == 0) { *out_len = 0; return HG_OK; }
    if (len > INT_MAX) return hg__fail(HG_ERR_INVALID, "texto grande demais");
    const unsigned char* s = (const unsigned char*)utf8;
    int n = 0;
    for (size_t i = 0; i < len;) {
        uint32_t c = s[i], need, min;
        if (c < 0x80) { need = 0; min = 0; }
        else if ((c & 0xE0) == 0xC0) { need = 1; min = 0x80; c &= 0x1F; }
        else if ((c & 0xF0) == 0xE0) { need = 2; min = 0x800; c &= 0x0F; }
        else if ((c & 0xF8) == 0xF0) { need = 3; min = 0x10000; c &= 0x07; }
        else return hg__fail(HG_ERR_INVALID, "texto não é UTF-8 válido");
        for (uint32_t k = 1; k <= need; k++) {
            if (i + k >= len || (s[i + k] & 0xC0) != 0x80) return hg__fail(HG_ERR_INVALID, "texto não é UTF-8 válido");
            c = (c << 6) | (s[i + k] & 0x3F);
        }
        if (c < min || c > 0x10FFFF || (c >= 0xD800 && c <= 0xDFFF))
            return hg__fail(HG_ERR_INVALID, "texto não é UTF-8 válido");
        i += need + 1;
        int units = c >= 0x10000 ? 2 : 1;
        if (out) {
            if (n + units > out_cap) return hg__fail(HG_ERR_INVALID, "texto: buffer UTF-16 pequeno");
            if (units == 2) {
                c -= 0x10000;
                out[n] = (WCHAR)(0xD800 + (c >> 10));
                out[n + 1] = (WCHAR)(0xDC00 + (c & 0x3FF));
            } else {
                out[n] = (WCHAR)c;
            }
        }
        n += units;
    }
    *out_len = n;
    return HG_OK;
}

/* ---- Sistema e fontes --------------------------------------------------------- */

static void shapes_destroy(ct_state* st);

static void font_clear_cache(ct_font* f) {
    for (int k = 0; k < HG_FORMAT_CACHE; k++) {
        if (f->fonts[k]) CFRelease(f->fonts[k]);
        f->fonts[k] = NULL;
        f->sizes[k] = 0;
    }
    if (f->desc) CFRelease(f->desc);
    f->desc = NULL;
}

hg_result hg__text_system_get(hg_context* ctx, hg_text_system** out) {
    if (!ctx->text) {
        hg_text_system* ts = calloc(1, sizeof *ts);
        ct_state* st = calloc(1, sizeof *st);
        hg_atlas* atlas = hg__atlas_create(HG_GLYPH_ATLAS_SIZE, HG_GLYPH_ATLAS_SIZE);
        if (!ts || !st || !atlas) {
            free(ts);
            free(st);
            hg__atlas_destroy(atlas);
            return hg__fail(HG_ERR_OOM, "texto: sem memória");
        }
        ts->atlas = atlas;
        ts->impl = st;
        ctx->text = ts;
    }
    *out = ctx->text;
    return HG_OK;
}

void hg__text_system_destroy(hg_text_system* ts) {
    if (!ts) return;
    ct_state* st = state_of(ts);
    if (st) {
        for (uint32_t i = 0; i < st->font_count; i++) {
            font_clear_cache(&st->fonts[i]);
            if (st->fonts[i].family) CFRelease(st->fonts[i].family);
        }
        free(st->fonts);
        for (uint32_t i = 0; i < st->face_count; i++) CFRelease(st->faces[i]);
        free(st->faces);
        free(st->scratch);
        shapes_destroy(st);
        free(st);
    }
    hg__atlas_destroy(ts->atlas);
    free(ts);
}

static uint8_t* scratch(ct_state* st, size_t bytes) {
    if (bytes > st->scratch_size) {
        uint8_t* grown = realloc(st->scratch, bytes);
        if (!grown) return NULL;
        st->scratch = grown;
        st->scratch_size = bytes;
    }
    return st->scratch;
}

/* Famílias do Windows -> macOS. NULL = fonte de interface do sistema (SF Pro). */
static const struct { const char* windows; const char* mac; } k_aliases[] = {
    { "Segoe UI", NULL },
    { "Segoe UI Variable", NULL },
    { "system-ui", NULL },
    { "Consolas", "Menlo" },
    { "Cascadia Code", "Menlo" },
    { "Cascadia Mono", "Menlo" },
    { "Courier New", "Courier New" },
    { "Segoe UI Symbol", "Apple Symbols" },
    { "Segoe UI Emoji", "Apple Color Emoji" },
};

/* *out = família a usar (retida; NULL = sistema). 0 se o nome não é alias. */
static int resolve_alias(const char* family, CFStringRef* out) {
    for (size_t i = 0; i < sizeof k_aliases / sizeof k_aliases[0]; i++) {
        if (strcmp(family, k_aliases[i].windows) != 0) continue;
        *out = k_aliases[i].mac ? CFStringCreateWithCString(NULL, k_aliases[i].mac, kCFStringEncodingUTF8) : NULL;
        return 1;
    }
    return 0;
}

static CFArrayRef family_faces(CFStringRef family) {
    const void* keys[] = { kCTFontFamilyNameAttribute };
    const void* vals[] = { family };
    CFDictionaryRef attrs = CFDictionaryCreate(NULL, keys, vals, 1, &kCFTypeDictionaryKeyCallBacks,
                                               &kCFTypeDictionaryValueCallBacks);
    CTFontDescriptorRef d = CTFontDescriptorCreateWithAttributes(attrs);
    const void* mandatory_keys[] = { kCTFontFamilyNameAttribute };
    CFSetRef mandatory = CFSetCreate(NULL, mandatory_keys, 1, &kCFTypeSetCallBacks);
    CFArrayRef list = CTFontDescriptorCreateMatchingFontDescriptors(d, mandatory);
    CFRelease(mandatory);
    CFRelease(d);
    CFRelease(attrs);
    return list; /* NULL ou vazio = família ausente */
}

/* Peso CSS (100..900) -> kCTFontWeightTrait (-1..1), pelos valores do NSFontWeight. */
static double ct_weight(float css) {
    static const double k[] = { -0.8, -0.6, -0.4, 0.0, 0.23, 0.3, 0.4, 0.56, 0.62 };
    double t = (css - 100.0) / 100.0;
    if (t <= 0) return k[0];
    if (t >= 8) return k[8];
    int i = (int)t;
    return k[i] + (k[i + 1] - k[i]) * (t - i);
}

static double desc_number(CTFontDescriptorRef d, CFStringRef trait, double fallback) {
    CFDictionaryRef traits = CTFontDescriptorCopyAttribute(d, kCTFontTraitsAttribute);
    double v = fallback;
    if (traits) {
        CFNumberRef n = CFDictionaryGetValue(traits, trait);
        if (n) {
            if (CFEqual(trait, kCTFontSymbolicTrait)) {
                uint32_t s = 0;
                CFNumberGetValue(n, kCFNumberSInt32Type, &s);
                v = s;
            } else {
                CFNumberGetValue(n, kCFNumberDoubleType, &v);
            }
        }
        CFRelease(traits);
    }
    return v;
}

/* Face da família mais próxima do peso/itálico pedidos. */
static CTFontDescriptorRef best_face(CFArrayRef faces, float weight, int italic) {
    CFIndex n = faces ? CFArrayGetCount(faces) : 0;
    double want = ct_weight(weight), best_score = 1e9;
    CTFontDescriptorRef best = NULL;
    for (CFIndex i = 0; i < n; i++) {
        CTFontDescriptorRef d = CFArrayGetValueAtIndex(faces, i);
        double w = desc_number(d, kCTFontWeightTrait, 0.0);
        int it = ((uint32_t)desc_number(d, kCTFontSymbolicTrait, 0.0) & kCTFontItalicTrait) != 0;
        double score = fabs(w - want) + (it != (italic != 0) ? 10.0 : 0.0);
        if (score < best_score) { best_score = score; best = d; }
    }
    return best ? CFRetain(best) : NULL;
}

/* Fonte do sistema (SF Pro) com peso e itálico: variável, aceita qualquer peso. */
static CTFontDescriptorRef system_face(float weight, int italic) {
    CTFontRef ui = CTFontCreateUIFontForLanguage(kCTFontUIFontSystem, 12.0, NULL);
    if (!ui) return NULL;
    CTFontDescriptorRef base = CTFontCopyFontDescriptor(ui);
    CFRelease(ui);
    double w = ct_weight(weight);
    uint32_t sym = italic ? kCTFontItalicTrait : 0;
    CFNumberRef wn = CFNumberCreate(NULL, kCFNumberDoubleType, &w);
    CFNumberRef sn = CFNumberCreate(NULL, kCFNumberSInt32Type, &sym);
    const void* tk[] = { kCTFontWeightTrait, kCTFontSymbolicTrait };
    const void* tv[] = { wn, sn };
    CFDictionaryRef traits = CFDictionaryCreate(NULL, tk, tv, 2, &kCFTypeDictionaryKeyCallBacks,
                                                &kCFTypeDictionaryValueCallBacks);
    const void* ak[] = { kCTFontTraitsAttribute };
    const void* av[] = { traits };
    CFDictionaryRef attrs = CFDictionaryCreate(NULL, ak, av, 1, &kCFTypeDictionaryKeyCallBacks,
                                               &kCFTypeDictionaryValueCallBacks);
    CTFontDescriptorRef d = CTFontDescriptorCreateCopyWithAttributes(base, attrs);
    CFRelease(attrs);
    CFRelease(traits);
    CFRelease(sn);
    CFRelease(wn);
    CFRelease(base);
    return d;
}

static hg_result font_desc(ct_font* f, CTFontDescriptorRef* out) {
    if (!f->desc) {
        if (f->family) {
            CFArrayRef faces = family_faces(f->family);
            f->desc = best_face(faces, f->weight, f->italic);
            if (faces) CFRelease(faces);
        }
        /* Família ausente: fonte do sistema (o DirectWrite também cai numa de reserva). */
        if (!f->desc) f->desc = system_face(f->weight, f->italic);
        if (!f->desc) return hg__fail(HG_ERR_DEVICE, "texto: CoreText sem fonte");
    }
    *out = f->desc;
    return HG_OK;
}

/* CTFont da fonte no tamanho (cache por fonte, como os formatos do DirectWrite). */
static hg_result font_at(ct_state* st, hg_font_id font, float size, CTFontRef* out) {
    if (font >= st->font_count || !(size > 0)) return hg__fail(HG_ERR_INVALID, "texto: fonte ou tamanho inválido");
    ct_font* f = &st->fonts[font];
    for (int k = 0; k < HG_FORMAT_CACHE; k++)
        if (f->fonts[k] && f->sizes[k] == size) { *out = f->fonts[k]; return HG_OK; }
    CTFontDescriptorRef d;
    hg_result r = font_desc(f, &d);
    if (r != HG_OK) return r;
    CTFontRef ct = CTFontCreateWithFontDescriptor(d, size, NULL);
    if (!ct) return hg__fail(HG_ERR_DEVICE, "texto: CTFontCreateWithFontDescriptor falhou");
    uint32_t slot = f->next++ % HG_FORMAT_CACHE;
    if (f->fonts[slot]) CFRelease(f->fonts[slot]);
    f->fonts[slot] = ct;
    f->sizes[slot] = size;
    *out = ct;
    return HG_OK;
}

hg_result hg_font_load(hg_context* ctx, const char* family_utf8, float weight, int italic, hg_font_id* out) {
    if (!ctx || !family_utf8 || !out) return hg__fail(HG_ERR_INVALID, "hg_font_load: argumento nulo");
    hg_text_system* ts;
    hg_result r = hg__text_system_get(ctx, &ts);
    if (r != HG_OK) return r;
    ct_state* st = state_of(ts);
    if (st->font_count == st->font_capacity) {
        uint32_t cap = st->font_capacity ? st->font_capacity * 2 : 8;
        ct_font* grown = realloc(st->fonts, sizeof *grown * cap);
        if (!grown) return hg__fail(HG_ERR_OOM, "hg_font_load: sem memória");
        st->fonts = grown;
        st->font_capacity = cap;
    }
    ct_font* f = &st->fonts[st->font_count];
    memset(f, 0, sizeof *f);
    if (!resolve_alias(family_utf8, &f->family)) {
        f->family = CFStringCreateWithCString(NULL, family_utf8, kCFStringEncodingUTF8);
        if (!f->family) return hg__fail(HG_ERR_INVALID, "hg_font_load: nome de família inválido");
    }
    f->weight = weight < 1 ? 400 : (weight > 999 ? 999 : weight);
    f->italic = italic != 0;
    *out = st->font_count++;
    return HG_OK;
}

hg_result hg_font_add_file(hg_context* ctx, const char* path_utf8) {
    if (!ctx || !path_utf8) return hg__fail(HG_ERR_INVALID, "hg_font_add_file: argumento nulo");
    hg_text_system* ts;
    hg_result r = hg__text_system_get(ctx, &ts);
    if (r != HG_OK) return r;
    CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, (const UInt8*)path_utf8, (CFIndex)strlen(path_utf8), false);
    if (!url) return hg__fail(HG_ERR_INVALID, "hg_font_add_file: caminho inválido");
    CFErrorRef err = NULL;
    bool ok = CTFontManagerRegisterFontsForURL(url, kCTFontManagerScopeProcess, &err);
    if (!ok && err && CFErrorGetCode(err) == kCTFontManagerErrorAlreadyRegistered) ok = true;
    if (err) CFRelease(err);
    CFRelease(url);
    if (!ok) return hg__fail(HG_ERR_INVALID, "fonte de arquivo: não abriu ou não é fonte");
    /* Faces já resolvidas podem ter caído na reserva antes de a família existir. */
    ct_state* st = state_of(ts);
    for (uint32_t i = 0; i < st->font_count; i++) font_clear_cache(&st->fonts[i]);
    shapes_destroy(st); /* o fallback de textos já moldados pode mudar */
    return HG_OK;
}

hg_result hg_font_family_exists(hg_context* ctx, const char* family_utf8, int* out) {
    if (!ctx || !family_utf8 || !out) return hg__fail(HG_ERR_INVALID, "hg_font_family_exists: argumento nulo");
    hg_text_system* ts;
    hg_result r = hg__text_system_get(ctx, &ts);
    if (r != HG_OK) return r;
    CFStringRef family = NULL;
    if (resolve_alias(family_utf8, &family) && !family) { *out = 1; return HG_OK; } /* fonte do sistema */
    if (!family) family = CFStringCreateWithCString(NULL, family_utf8, kCFStringEncodingUTF8);
    if (!family) return hg__fail(HG_ERR_INVALID, "hg_font_family_exists: nome inválido");
    CFArrayRef faces = family_faces(family);
    *out = faces && CFArrayGetCount(faces) > 0;
    if (faces) CFRelease(faces);
    CFRelease(family);
    return HG_OK;
}

/* Índice estável da face (pelo nome PostScript). UINT32_MAX = sem memória. */
static uint32_t face_id(ct_state* st, CTFontRef font) {
    CFStringRef name = CTFontCopyPostScriptName(font);
    if (!name) return UINT32_MAX;
    for (uint32_t i = 0; i < st->face_count; i++)
        if (CFEqual(st->faces[i], name)) { CFRelease(name); return i; }
    if (st->face_count == st->face_capacity) {
        uint32_t cap = st->face_capacity ? st->face_capacity * 2 : 8;
        CFStringRef* grown = realloc(st->faces, sizeof *grown * cap);
        if (!grown) { CFRelease(name); return UINT32_MAX; }
        st->faces = grown;
        st->face_capacity = cap;
    }
    st->faces[st->face_count] = name; /* a lista fica com a referência */
    return st->face_count++;
}

/* ---- Layout ------------------------------------------------------------------- */

typedef struct ct_layout {
    CFStringRef           str;
    CFAttributedStringRef attr;
    CTTypesetterRef       setter;
    CTLineRef*            lines;
    CFIndex               count;
    double                ascent, line_h;
    double                width;
} ct_layout;

static void layout_free(ct_layout* l) {
    for (CFIndex i = 0; i < l->count; i++) CFRelease(l->lines[i]);
    free(l->lines);
    if (l->setter) CFRelease(l->setter);
    if (l->attr) CFRelease(l->attr);
    if (l->str) CFRelease(l->str);
    memset(l, 0, sizeof *l);
}

static CFAttributedStringRef attributed(CTFontRef font, CFStringRef str) {
    const void* keys[] = { kCTFontAttributeName };
    const void* vals[] = { font };
    CFDictionaryRef attrs = CFDictionaryCreate(NULL, keys, vals, 1, &kCFTypeDictionaryKeyCallBacks,
                                               &kCFTypeDictionaryValueCallBacks);
    CFAttributedStringRef a = CFAttributedStringCreate(NULL, str, attrs);
    CFRelease(attrs);
    return a;
}

/* Quebra em linhas: hard breaks sempre; com max_width > 0 também por largura (palavra). */
static hg_result layout_make(ct_state* st, hg_font_id font, float size, const WCHAR* text, UINT32 len,
                             float max_width, ct_layout* l) {
    memset(l, 0, sizeof *l);
    CTFontRef ct;
    hg_result r = font_at(st, font, size, &ct);
    if (r != HG_OK) return r;
    l->ascent = CTFontGetAscent(ct);
    l->line_h = CTFontGetAscent(ct) + CTFontGetDescent(ct) + CTFontGetLeading(ct);
    l->str = CFStringCreateWithCharactersNoCopy(NULL, (const UniChar*)text, len, kCFAllocatorNull);
    l->attr = l->str ? attributed(ct, l->str) : NULL;
    l->setter = l->attr ? CTTypesetterCreateWithAttributedString(l->attr) : NULL;
    if (!l->setter) { layout_free(l); return hg__fail(HG_ERR_DEVICE, "texto: CTTypesetter falhou"); }
    double wrap = max_width > 0 ? max_width : HG_NO_WRAP_WIDTH;
    CFIndex cap = 0;
    for (CFIndex start = 0; start < (CFIndex)len;) {
        CFIndex n = CTTypesetterSuggestLineBreak(l->setter, start, wrap);
        if (n <= 0) n = 1;
        if (n > (CFIndex)len - start) n = (CFIndex)len - start;
        if (l->count == cap) {
            cap = cap ? cap * 2 : 4;
            CTLineRef* grown = realloc(l->lines, sizeof *grown * cap);
            if (!grown) { layout_free(l); return hg__fail(HG_ERR_OOM, "texto: sem memória"); }
            l->lines = grown;
        }
        CTLineRef line = CTTypesetterCreateLine(l->setter, CFRangeMake(start, n));
        if (!line) { layout_free(l); return hg__fail(HG_ERR_DEVICE, "texto: CTTypesetterCreateLine falhou"); }
        l->lines[l->count++] = line;
        double w = CTLineGetTypographicBounds(line, NULL, NULL, NULL);
        if (w > l->width) l->width = w;
        start += n;
    }
    return HG_OK;
}

/* Linhas para a altura: texto vazio ou terminado em quebra conta mais uma (como o DirectWrite). */
static CFIndex visual_lines(const ct_layout* l, const WCHAR* text, UINT32 len) {
    if (len == 0) return 1;
    WCHAR last = text[len - 1];
    return l->count + (last == '\n' || last == '\r' || last == 0x2028 || last == 0x2029);
}

/* Converte para UTF-16 numa pilha local se couber, senão no heap. */
typedef struct utf16_buf {
    WCHAR  stack[HG_STACK_UNITS];
    WCHAR* p;
    int    n;
} utf16_buf;

static hg_result utf16_open(utf16_buf* b, const char* utf8, size_t len) {
    b->p = b->stack;
    b->n = 0;
    int n = 0;
    hg_result r = hg__utf8_to_utf16(utf8, len, NULL, 0, &n);
    if (r != HG_OK) return r;
    if (n > HG_STACK_UNITS && !(b->p = malloc(sizeof(WCHAR) * (size_t)n))) {
        b->p = b->stack;
        return hg__fail(HG_ERR_OOM, "texto: sem memória");
    }
    hg__utf8_to_utf16(utf8, len, b->p, n, &n);
    b->n = n;
    return HG_OK;
}

static void utf16_close(utf16_buf* b) {
    if (b->p != b->stack) free(b->p);
}

hg_result hg_text_measure(hg_context* ctx, hg_font_id font, float size_px, const char* utf8, size_t len,
                          float max_width, hg_text_metrics* out) {
    if (!ctx || !out || (!utf8 && len)) return hg__fail(HG_ERR_INVALID, "hg_text_measure: argumento nulo");
    hg_text_system* ts;
    hg_result r = hg__text_system_get(ctx, &ts);
    utf16_buf b;
    if (r == HG_OK) r = utf16_open(&b, utf8, len);
    if (r != HG_OK) return r;
    ct_layout l;
    r = layout_make(state_of(ts), font, size_px, b.p, (UINT32)b.n, max_width, &l);
    if (r == HG_OK) {
        out->width = (float)l.width;
        out->height = (float)(l.line_h * (double)visual_lines(&l, b.p, (UINT32)b.n));
        out->baseline = (float)l.ascent;
        layout_free(&l);
    }
    utf16_close(&b);
    return r;
}

hg_result hg_draw_text(hg_draw_list* dl, hg_font_id font, float size_px, float x, float y, float max_width,
                       hg_color color, const char* utf8, size_t len) {
    if (!dl || (!utf8 && len)) return hg__fail(HG_ERR_INVALID, "hg_draw_text: argumento nulo");
    int n = 0;
    hg_result r = hg__utf8_to_utf16(utf8, len, NULL, 0, &n);
    if (r != HG_OK || n == 0) return r;

    hg_batch* b = hg__draw_list_batch(dl);
    hg_text_run* run = b ? hg_arena_alloc(&dl->arena, sizeof *run, _Alignof(hg_text_run)) : NULL;
    WCHAR* wide = run ? hg_arena_alloc(&dl->arena, sizeof(WCHAR) * (size_t)n, _Alignof(WCHAR)) : NULL;
    if (!wide) return hg__fail(HG_ERR_OOM, "hg_draw_text: sem memória");
    hg__utf8_to_utf16(utf8, len, wide, n, &n);

    *run = (hg_text_run){ NULL, font, size_px, x, y, max_width, color, wide, (UINT32)n, 0 };
    if (b->texts_last) b->texts_last->next = run; else b->texts_first = run;
    b->texts_last = run;
    b->text_count++;
    return HG_OK;
}

/* ---- Glyphs -> atlas ------------------------------------------------------------ */

/* Chave exata (sem hash): face 16 bits | tamanho*4 24 bits | glyph 16 bits | subpixel 2 bits. */
static uint64_t glyph_key(uint32_t face, float size, CGGlyph glyph, int sub) {
    uint64_t size_q = (uint64_t)lroundf(size * 4.0f) & 0xffffff;
    return ((uint64_t)(face & 0xffff) << 48) | (size_q << 24) | ((uint64_t)glyph << 2) | (uint64_t)sub;
}

static uint64_t pack_offset(int32_t left, int32_t top) { return ((uint64_t)(uint32_t)left << 32) | (uint32_t)top; }
static int32_t offset_left(uint64_t u) { return (int32_t)(u >> 32); }
static int32_t offset_top(uint64_t u) { return (int32_t)(u & 0xffffffffu); }

typedef struct draw_ctx {
    hg_text_system*    ts;
    ct_state*          st;
    const hg_text_run* run;
    uint64_t           frame;
    hg_glyph_sink*     sink;
} draw_ctx;

/* Rasteriza a cobertura do glyph (canal alfa: emoji colorido vira silhueta, como no R8 do
 * Windows) com o deslocamento de subpixel; grava no atlas o offset da caixa até a pena. */
static hg_result rasterize(draw_ctx* c, CTFontRef font, CGGlyph glyph, int sub, uint64_t key) {
    CGRect r;
    CTFontGetBoundingRectsForGlyphs(font, kCTFontOrientationHorizontal, &glyph, &r, 1);
    double sx = (double)sub / HG_SUBPIXEL_STEPS;
    int32_t left = 0, top = 0;
    uint32_t w = 0, h = 0;
    if (!CGRectIsEmpty(r) && !CGRectIsNull(r)) {
        /* 1 px de folga: o antialias passa um pouco da caixa geométrica. */
        left = (int32_t)floor(r.origin.x + sx) - 1;
        int32_t right = (int32_t)ceil(r.origin.x + r.size.width + sx) + 1;
        int32_t bottom = (int32_t)floor(r.origin.y) - 1;            /* y para cima */
        top = (int32_t)ceil(r.origin.y + r.size.height) + 1;
        w = (uint32_t)(right - left);
        h = (uint32_t)(top - bottom);
    }
    hg_rect uv;
    int inserted = 0;
    hg_result res = hg__atlas_get_or_insert(c->ts->atlas, key, w, h, c->frame, &uv, &inserted);
    if (res != HG_OK) return res;
    hg__atlas_set_user(c->ts->atlas, key, pack_offset(left, -top)); /* topo em y para baixo */
    size_t pixels = (size_t)w * h;
    if (!inserted || pixels == 0) return HG_OK;

    uint8_t* buf = scratch(c->st, pixels);
    if (!buf) return hg__fail(HG_ERR_OOM, "texto: sem memória para raster");
    memset(buf, 0, pixels);
    CGContextRef cg = CGBitmapContextCreate(buf, w, h, 8, w, NULL, (CGBitmapInfo)kCGImageAlphaOnly);
    if (!cg) return hg__fail(HG_ERR_DEVICE, "texto: CGBitmapContextCreate falhou");
    CGContextSetAllowsAntialiasing(cg, true);
    CGContextSetShouldAntialias(cg, true);
    CGContextSetAllowsFontSmoothing(cg, false);
    CGContextSetShouldSmoothFonts(cg, false);
    CGContextSetAllowsFontSubpixelPositioning(cg, true);
    CGContextSetShouldSubpixelPositionFonts(cg, true);
    CGContextSetShouldSubpixelQuantizeFonts(cg, false);
    CGContextSetGrayFillColor(cg, 1.0, 1.0);
    int32_t bottom = top - (int32_t)h;
    CGPoint pos = { sx - left, -bottom };
    CTFontDrawGlyphs(font, &glyph, &pos, 1, cg);
    CGContextFlush(cg);
    CGContextRelease(cg);
    /* A linha 0 do bitmap é o topo da imagem: já no sentido do atlas. */
    return c->sink->upload(c->sink->user, uv, buf, w);
}

static hg_result draw_glyph(draw_ctx* c, CTFontRef font, uint32_t face, float size, CGGlyph glyph, double x, double y) {
    float ix = floorf((float)x), iy = floorf((float)y + 0.5f);
    int sub = (int)(((float)x - ix) * HG_SUBPIXEL_STEPS) % HG_SUBPIXEL_STEPS;
    uint64_t key = glyph_key(face, size, glyph, sub);

    hg_result r = HG_OK;
    if (!hg__atlas_contains(c->ts->atlas, key)) r = rasterize(c, font, glyph, sub, key);
    if (r == HG_ERR_OOM && !hg__atlas_contains(c->ts->atlas, key)) {
        c->ts->skipped_glyphs++; /* atlas cheio neste frame: pula o glyph, mantém o frame */
        return HG_OK;
    }
    hg_rect uv = { 0 };
    int inserted;
    uint64_t user;
    if (r == HG_OK) r = hg__atlas_get_or_insert(c->ts->atlas, key, 0, 0, c->frame, &uv, &inserted);
    if (r != HG_OK || uv.w == 0 || uv.h == 0 || !hg__atlas_get_user(c->ts->atlas, key, &user)) return r;

    hg_glyph_instance g;
    g.rect = (hg_rect){ ix + (float)offset_left(user), iy + (float)offset_top(user), uv.w, uv.h };
    g.uv = uv;
    g.color = c->run->color;
    return c->sink->emit(c->sink->user, &g);
}

#define HG_RUN_STACK 256

/* ---- Cache de texto moldado ------------------------------------------------------
 * A UI redesenha os mesmos textos a cada frame. Moldar com o CoreText (typesetter, quebra
 * de linha, CTLine) custa bem mais que desenhar os glyphs, então o resultado fica guardado:
 * fonte de cada trecho e glyphs com posição relativa à origem do texto. Chave: fonte,
 * tamanho, largura e o texto UTF-16 inteiro (comparado, não só o hash). Tabela de
 * endereçamento aberto; ao passar de 3/4 cheia, sai o que não foi usado neste frame. */

#define HG_SHAPE_SLOTS 2048 /* potência de 2 */

typedef struct ct_seg {
    CTFontRef font; /* retida */
    uint32_t  face;
    float     size;
} ct_seg;

typedef struct ct_glyph {
    double   x, base, y; /* desenho em (run.x + x, (run.y + base) - y), como sem cache */
    uint32_t seg;
    CGGlyph  glyph;
} ct_glyph;

typedef struct ct_shaped {
    uint64_t  hash; /* 0 = vazio */
    uint64_t  used; /* último frame */
    hg_font_id font;
    float     size, max_width;
    UINT32    len;
    WCHAR*    text;
    ct_seg*   segs;
    uint32_t  seg_count;
    ct_glyph* glyphs;
    uint32_t  glyph_count;
} ct_shaped;

typedef struct ct_shapes {
    ct_shaped slots[HG_SHAPE_SLOTS];
    uint32_t  count;
} ct_shapes;

static void shaped_free(ct_shaped* e) {
    for (uint32_t i = 0; i < e->seg_count; i++) CFRelease(e->segs[i].font);
    free(e->segs);
    free(e->glyphs);
    free(e->text);
    memset(e, 0, sizeof *e);
}

static void shapes_destroy(ct_state* st) {
    if (!st->shapes) return;
    for (uint32_t i = 0; i < HG_SHAPE_SLOTS; i++)
        if (st->shapes->slots[i].hash) shaped_free(&st->shapes->slots[i]);
    free(st->shapes);
    st->shapes = NULL;
}

static uint64_t shape_hash(const hg_text_run* run) {
    uint64_t h = 0xcbf29ce484222325ull;
#define HG_MIX(v) do { h ^= (uint64_t)(v); h *= 0x100000001b3ull; } while (0)
    uint32_t bits;
    HG_MIX(run->font);
    memcpy(&bits, &run->size, 4); HG_MIX(bits);
    memcpy(&bits, &run->max_width, 4); HG_MIX(bits);
    for (UINT32 i = 0; i < run->len; i++) HG_MIX(run->text[i]);
#undef HG_MIX
    return h ? h : 1;
}

static int shape_matches(const ct_shaped* e, uint64_t hash, const hg_text_run* run) {
    return e->hash == hash && e->font == run->font && e->size == run->size && e->max_width == run->max_width &&
           e->len == run->len && memcmp(e->text, run->text, sizeof(WCHAR) * run->len) == 0;
}

static ct_shaped* shape_find(ct_shapes* t, uint64_t hash, const hg_text_run* run) {
    for (uint32_t i = (uint32_t)hash & (HG_SHAPE_SLOTS - 1);; i = (i + 1) & (HG_SHAPE_SLOTS - 1)) {
        ct_shaped* e = &t->slots[i];
        if (!e->hash) return NULL;
        if (shape_matches(e, hash, run)) return e;
    }
}

/* Vaga para `hash`, liberando entradas velhas se a tabela encheu. NULL = cheia de entradas
 * usadas neste frame (o texto é desenhado sem cache). */
static ct_shaped* shape_slot(ct_shapes* t, uint64_t hash, uint64_t frame) {
    if (t->count >= HG_SHAPE_SLOTS * 3 / 4) {
        /* Reinsere as do frame atual numa tabela limpa (endereçamento aberto não remove no lugar). */
        ct_shaped* keep = malloc(sizeof *keep * t->count);
        if (!keep) return NULL;
        uint32_t n = 0;
        for (uint32_t i = 0; i < HG_SHAPE_SLOTS; i++) {
            ct_shaped* e = &t->slots[i];
            if (!e->hash) continue;
            if (e->used == frame) keep[n++] = *e;
            else shaped_free(e);
        }
        memset(t->slots, 0, sizeof t->slots);
        t->count = 0;
        for (uint32_t k = 0; k < n; k++) {
            uint32_t i = (uint32_t)keep[k].hash & (HG_SHAPE_SLOTS - 1);
            while (t->slots[i].hash) i = (i + 1) & (HG_SHAPE_SLOTS - 1);
            t->slots[i] = keep[k];
            t->count++;
        }
        free(keep);
        if (t->count >= HG_SHAPE_SLOTS * 3 / 4) return NULL;
    }
    uint32_t i = (uint32_t)hash & (HG_SHAPE_SLOTS - 1);
    while (t->slots[i].hash) i = (i + 1) & (HG_SHAPE_SLOTS - 1);
    return &t->slots[i];
}

/* Molda `run` com o CoreText e grava fontes e glyphs em `e` (hash ainda 0 em caso de erro). */
static hg_result shape(ct_state* st, const hg_text_run* run, ct_shaped* e) {
    ct_layout l;
    hg_result r = layout_make(st, run->font, run->size, run->text, run->len, run->max_width, &l);
    if (r != HG_OK) return r;
    uint32_t seg_cap = 0, glyph_cap = 0;
    for (CFIndex i = 0; i < l.count; i++) {
        CFArrayRef runs = CTLineGetGlyphRuns(l.lines[i]);
        CFIndex nr = CFArrayGetCount(runs);
        seg_cap += (uint32_t)nr;
        for (CFIndex k = 0; k < nr; k++) glyph_cap += (uint32_t)CTRunGetGlyphCount(CFArrayGetValueAtIndex(runs, k));
    }
    e->segs = seg_cap ? malloc(sizeof *e->segs * seg_cap) : NULL;
    e->glyphs = glyph_cap ? malloc(sizeof *e->glyphs * glyph_cap) : NULL;
    e->text = run->len ? malloc(sizeof(WCHAR) * run->len) : NULL;
    if ((seg_cap && !e->segs) || (glyph_cap && !e->glyphs) || (run->len && !e->text)) {
        r = hg__fail(HG_ERR_OOM, "texto: sem memória");
        goto done;
    }
    for (CFIndex i = 0; i < l.count && r == HG_OK; i++) {
        double base = l.ascent + l.line_h * (double)i;
        CFArrayRef runs = CTLineGetGlyphRuns(l.lines[i]);
        for (CFIndex k = 0; k < CFArrayGetCount(runs); k++) {
            CTRunRef cr = CFArrayGetValueAtIndex(runs, k);
            CFIndex n = CTRunGetGlyphCount(cr);
            CTFontRef font = CFDictionaryGetValue(CTRunGetAttributes(cr), kCTFontAttributeName);
            if (n <= 0 || !font) continue;
            uint32_t face = face_id(st, font);
            if (face == UINT32_MAX) { r = hg__fail(HG_ERR_OOM, "texto: sem memória para faces"); break; }
            uint32_t seg = e->seg_count++;
            e->segs[seg] = (ct_seg){ (CTFontRef)CFRetain(font), face, (float)CTFontGetSize(font) };
            ct_glyph* g = e->glyphs + e->glyph_count;
            CGGlyph gs[HG_RUN_STACK];
            CGPoint ps[HG_RUN_STACK];
            for (CFIndex at = 0; at < n; at += HG_RUN_STACK) {
                CFIndex m = n - at < HG_RUN_STACK ? n - at : HG_RUN_STACK;
                CTRunGetGlyphs(cr, CFRangeMake(at, m), gs);
                CTRunGetPositions(cr, CFRangeMake(at, m), ps);
                for (CFIndex j = 0; j < m; j++)
                    g[at + j] = (ct_glyph){ ps[j].x, base, ps[j].y, seg, gs[j] };
            }
            e->glyph_count += (uint32_t)n;
        }
    }
    if (r == HG_OK) {
        if (run->len) memcpy(e->text, run->text, sizeof(WCHAR) * run->len);
        e->font = run->font;
        e->size = run->size;
        e->max_width = run->max_width;
        e->len = run->len;
    }
done:
    layout_free(&l);
    if (r != HG_OK) shaped_free(e);
    return r;
}

static hg_result draw_shaped(draw_ctx* c, const ct_shaped* e) {
    hg_result r = HG_OK;
    for (uint32_t i = 0; i < e->glyph_count && r == HG_OK; i++) {
        const ct_glyph* g = &e->glyphs[i];
        const ct_seg* s = &e->segs[g->seg];
        r = draw_glyph(c, s->font, s->face, s->size, g->glyph, c->run->x + g->x, (c->run->y + g->base) - g->y);
    }
    return r;
}

void hg__text_bounds(hg_text_system* ts, const hg_text_run* run, uint64_t frame, hg_rect* box) {
    (void)ts; (void)run; (void)frame; (void)box; /* o Metal sempre desenha o quadro inteiro */
}

hg_result hg__text_render_run(hg_text_system* ts, const hg_text_run* run, uint64_t frame, hg_glyph_sink* sink) {
    ct_state* st = state_of(ts);
    draw_ctx c = { ts, st, run, frame, sink };
    if (!st->shapes) st->shapes = calloc(1, sizeof *st->shapes);
    uint64_t hash = shape_hash(run);
    ct_shaped* e = st->shapes ? shape_find(st->shapes, hash, run) : NULL;
    if (!e) {
        ct_shaped* slot = st->shapes ? shape_slot(st->shapes, hash, frame) : NULL;
        ct_shaped tmp = { 0 };
        ct_shaped* dst = slot ? slot : &tmp;
        ts->shaped++;
        hg_result r = shape(st, run, dst);
        if (r != HG_OK) return r;
        dst->hash = hash;
        if (!slot) { /* sem vaga: desenha e descarta */
            r = draw_shaped(&c, dst);
            shaped_free(dst);
            return r;
        }
        st->shapes->count++;
        e = slot;
    }
    e->used = frame;
    return draw_shaped(&c, e);
}

/* ---- Cursor e hit test (uma linha) ------------------------------------------------ */

/* Bytes do codepoint UTF-8 que começa com `lead` (UTF-8 já validado). */
static size_t utf8_width(unsigned char lead) {
    if (lead < 0x80) return 1;
    if (lead < 0xE0) return 2;
    if (lead < 0xF0) return 3;
    return 4;
}

/* Avança um codepoint: devolve bytes consumidos e soma as unidades UTF-16 em *pos. */
static size_t step(const char* utf8, size_t b, CFIndex* pos) {
    size_t w = utf8_width((unsigned char)utf8[b]);
    *pos += w == 4 ? 2 : 1;
    return w;
}

typedef struct one_line {
    utf16_buf             buf;
    CFStringRef           str;
    CFAttributedStringRef attr;
    CTLineRef             line;
} one_line;

static hg_result line_open(one_line* l, hg_context* ctx, hg_font_id font, float size, const char* utf8, size_t len) {
    memset(l, 0, sizeof *l);
    l->buf.p = l->buf.stack;
    if (!ctx || (!utf8 && len)) return hg__fail(HG_ERR_INVALID, "texto: argumento nulo");
    hg_text_system* ts;
    hg_result r = hg__text_system_get(ctx, &ts);
    if (r == HG_OK) r = utf16_open(&l->buf, utf8, len);
    CTFontRef ct = NULL;
    if (r == HG_OK) r = font_at(state_of(ts), font, size, &ct);
    if (r != HG_OK) return r;
    l->str = CFStringCreateWithCharactersNoCopy(NULL, (const UniChar*)l->buf.p, l->buf.n, kCFAllocatorNull);
    l->attr = l->str ? attributed(ct, l->str) : NULL;
    l->line = l->attr ? CTLineCreateWithAttributedString(l->attr) : NULL;
    return l->line ? HG_OK : hg__fail(HG_ERR_DEVICE, "texto: CTLine falhou");
}

static void line_close(one_line* l) {
    if (l->line) CFRelease(l->line);
    if (l->attr) CFRelease(l->attr);
    if (l->str) CFRelease(l->str);
    utf16_close(&l->buf);
}

static float x_at(const one_line* l, CFIndex pos) {
    if (l->buf.n == 0) return 0.0f;
    if (pos > l->buf.n) pos = l->buf.n;
    return (float)CTLineGetOffsetForStringIndex(l->line, pos, NULL);
}

hg_result hg_text_caret_x(hg_context* ctx, hg_font_id font, float size_px, const char* utf8, size_t len,
                          size_t byte_index, float* out_x) {
    if (!out_x || byte_index > len) return hg__fail(HG_ERR_INVALID, "hg_text_caret_x: argumento inválido");
    one_line l;
    hg_result r = line_open(&l, ctx, font, size_px, utf8, len);
    if (r == HG_OK) {
        CFIndex pos = 0;
        for (size_t b = 0; b < byte_index;) b += step(utf8, b, &pos);
        *out_x = x_at(&l, pos);
    }
    line_close(&l);
    return r;
}

hg_result hg_text_hit_test(hg_context* ctx, hg_font_id font, float size_px, const char* utf8, size_t len, float x,
                           size_t* out_byte_index) {
    if (!out_byte_index) return hg__fail(HG_ERR_INVALID, "hg_text_hit_test: argumento nulo");
    *out_byte_index = 0;
    one_line l;
    hg_result r = line_open(&l, ctx, font, size_px, utf8, len);
    if (r == HG_OK && l.buf.n > 0) {
        CFIndex target = CTLineGetStringIndexForPosition(l.line, CGPointMake(x, 0));
        if (target == kCFNotFound || target < 0) target = 0;
        size_t b = 0;
        for (CFIndex pos = 0; b < len && pos < target;) b += step(utf8, b, &pos);
        *out_byte_index = b;
    }
    line_close(&l);
    return r;
}

hg_result hg_text_caret_positions(hg_context* ctx, hg_font_id font, float size_px, const char* utf8, size_t len,
                                  float* out_x, size_t count) {
    if (!out_x || count == 0) return hg__fail(HG_ERR_INVALID, "hg_text_caret_positions: argumento nulo");
    one_line l;
    hg_result r = line_open(&l, ctx, font, size_px, utf8, len);
    if (r == HG_OK) {
        CFIndex pos = 0;
        size_t k = 0, b = 0;
        for (; b < len && k + 1 < count; k++) {
            out_x[k] = x_at(&l, pos);
            b += step(utf8, b, &pos);
        }
        if (b < len || k + 1 != count)
            r = hg__fail(HG_ERR_INVALID, "hg_text_caret_positions: count != codepoints + 1");
        else
            out_x[k] = x_at(&l, l.buf.n);
    }
    line_close(&l);
    return r;
}
