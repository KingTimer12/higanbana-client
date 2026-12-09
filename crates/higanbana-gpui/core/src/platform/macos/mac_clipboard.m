/* mac_clipboard.m — área de transferência (NSPasteboard): texto, HTML e tabela (TSV) em UTF-8. */
#import <Cocoa/Cocoa.h>
#include "hgui.h"
#include "error.h"
#include <string.h>

static NSPasteboardType type_of(hg_clipboard_format f) {
    switch (f) {
    case HG_CLIPBOARD_TEXT: return NSPasteboardTypeString;
    case HG_CLIPBOARD_HTML: return NSPasteboardTypeHTML;
    case HG_CLIPBOARD_TSV: return NSPasteboardTypeTabularText;
    default: return nil;
    }
}

hg_result hg_clipboard_set(const hg_clipboard_item* items, uint32_t count) {
    if (!items && count) return hg__fail(HG_ERR_INVALID, "hg_clipboard_set: argumento nulo");
    @autoreleasepool {
        /* Valida e converte tudo antes de limpar: erro não apaga o conteúdo anterior. */
        NSMutableArray<NSString*>* strings = [NSMutableArray arrayWithCapacity:count];
        NSMutableArray<NSPasteboardType>* types = [NSMutableArray arrayWithCapacity:count];
        for (uint32_t i = 0; i < count; i++) {
            const hg_clipboard_item* it = &items[i];
            NSPasteboardType t = type_of(it->format);
            if (!t) return hg__fail(HG_ERR_INVALID, "hg_clipboard_set: formato desconhecido");
            if (!it->utf8 && it->len) return hg__fail(HG_ERR_INVALID, "hg_clipboard_set: item nulo");
            NSString* s = it->len ? [[NSString alloc] initWithBytes:it->utf8 length:it->len encoding:NSUTF8StringEncoding] : @"";
            if (!s) return hg__fail(HG_ERR_INVALID, "hg_clipboard_set: UTF-8 inválido");
            [strings addObject:s];
            [types addObject:t];
        }
        NSPasteboard* pb = [NSPasteboard generalPasteboard];
        [pb clearContents];
        for (NSUInteger i = 0; i < strings.count; i++)
            if (![pb setString:strings[i] forType:types[i]])
                return hg__fail(HG_ERR_DEVICE, "hg_clipboard_set: NSPasteboard recusou");
    }
    return HG_OK;
}

hg_result hg_clipboard_get(hg_clipboard_format format, char* out, size_t cap, size_t* out_len) {
    if (!out_len || (!out && cap)) return hg__fail(HG_ERR_INVALID, "hg_clipboard_get: argumento nulo");
    *out_len = 0;
    NSPasteboardType t = type_of(format);
    if (!t) return hg__fail(HG_ERR_INVALID, "hg_clipboard_get: formato desconhecido");
    @autoreleasepool {
        NSString* s = [[NSPasteboard generalPasteboard] stringForType:t];
        if (!s) return HG_OK;
        const char* bytes = s.UTF8String;
        size_t n = bytes ? strlen(bytes) : 0;
        *out_len = n;
        if (n && cap >= n) memcpy(out, bytes, n);
    }
    return HG_OK;
}

hg_result hg_clipboard_set_text(const char* utf8, size_t len) {
    if (!utf8 && len) return hg__fail(HG_ERR_INVALID, "hg_clipboard_set_text: argumento nulo");
    hg_clipboard_item it = { HG_CLIPBOARD_TEXT, utf8, len };
    return hg_clipboard_set(&it, 1);
}

hg_result hg_clipboard_get_text(char* out, size_t cap, size_t* out_len) {
    return hg_clipboard_get(HG_CLIPBOARD_TEXT, out, cap, out_len);
}
