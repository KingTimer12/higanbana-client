/* mac_clipboard.m — texto UTF-8 na área de transferência (NSPasteboard, tipo string). */
#import <Cocoa/Cocoa.h>
#include "hgui.h"
#include "error.h"
#include <string.h>

hg_result hg_clipboard_set_text(const char* utf8, size_t len) {
    if (!utf8 && len) return hg__fail(HG_ERR_INVALID, "hg_clipboard_set_text: argumento nulo");
    @autoreleasepool {
        NSString* s = len ? [[NSString alloc] initWithBytes:utf8 length:len encoding:NSUTF8StringEncoding] : @"";
        if (!s) return hg__fail(HG_ERR_INVALID, "hg_clipboard_set_text: UTF-8 inválido");
        NSPasteboard* pb = [NSPasteboard generalPasteboard];
        [pb clearContents];
        if (![pb setString:s forType:NSPasteboardTypeString])
            return hg__fail(HG_ERR_DEVICE, "hg_clipboard_set_text: NSPasteboard recusou");
    }
    return HG_OK;
}

hg_result hg_clipboard_get_text(char* out, size_t cap, size_t* out_len) {
    if (!out_len || (!out && cap)) return hg__fail(HG_ERR_INVALID, "hg_clipboard_get_text: argumento nulo");
    *out_len = 0;
    @autoreleasepool {
        NSString* s = [[NSPasteboard generalPasteboard] stringForType:NSPasteboardTypeString];
        if (!s) return HG_OK;
        const char* bytes = s.UTF8String;
        size_t n = bytes ? strlen(bytes) : 0;
        *out_len = n;
        if (n && cap >= n) memcpy(out, bytes, n);
    }
    return HG_OK;
}
