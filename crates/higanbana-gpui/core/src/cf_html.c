/* cf_html.c — cabeçalho CF_HTML ("HTML Format" do Windows), em C portável para os testes
 * rodarem em qualquer SO. Os offsets são em bytes (UTF-8) desde o início do buffer; cada um
 * ocupa 10 dígitos, então o tamanho do cabeçalho não depende dos valores. */
#include "hgui.h"
#include "hgui_internal.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const char k_header[] =
    "Version:0.9\r\nStartHTML:%010zu\r\nEndHTML:%010zu\r\nStartFragment:%010zu\r\nEndFragment:%010zu\r\n";
static const char k_pre[] = "<html><body>\r\n<!--StartFragment-->";
static const char k_post[] = "<!--EndFragment-->\r\n</body></html>";

size_t hg__cf_html_build(const char* fragment, size_t len, char* out, size_t cap) {
    /* "%010zu" vira 10 dígitos: o cabeçalho tem o tamanho do molde com 4 * (10 - 6) a mais. */
    size_t header = sizeof k_header - 1 + 4 * (10 - 6);
    size_t pre = sizeof k_pre - 1, post = sizeof k_post - 1;
    size_t start_html = header, start_frag = header + pre;
    size_t end_frag = start_frag + len, end_html = end_frag + post;
    if (!out || cap < end_html + 1) return end_html;
    int n = snprintf(out, cap, k_header, start_html, end_html, start_frag, end_frag);
    if (n < 0 || (size_t)n != header) return 0; /* não acontece: offsets cabem em 10 dígitos */
    memcpy(out + header, k_pre, pre);
    if (len) memcpy(out + start_frag, fragment, len);
    memcpy(out + end_frag, k_post, post);
    out[end_html] = 0;
    return end_html;
}

/* Valor numérico depois de `key` no cabeçalho (antes do primeiro '<'). */
static int field(const char* cf, size_t len, const char* key, size_t* out) {
    size_t k = strlen(key);
    for (size_t i = 0; i + k < len && cf[i] != '<'; i++) {
        if (memcmp(cf + i, key, k) != 0) continue;
        size_t v = 0, j = i + k;
        if (j >= len || cf[j] < '0' || cf[j] > '9') return 0;
        for (; j < len && cf[j] >= '0' && cf[j] <= '9'; j++) v = v * 10 + (size_t)(cf[j] - '0');
        *out = v;
        return 1;
    }
    return 0;
}

int hg__cf_html_fragment(const char* cf, size_t len, size_t* start, size_t* end) {
    size_t s, e;
    if (!cf || !start || !end) return 0;
    if (!field(cf, len, "StartFragment:", &s) || !field(cf, len, "EndFragment:", &e)) return 0;
    if (s > e || e > len) return 0;
    *start = s;
    *end = e;
    return 1;
}
