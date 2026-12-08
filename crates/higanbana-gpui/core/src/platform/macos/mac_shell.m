/* mac_shell.m — hg_open_url (NSWorkspace openURL) e hg_reveal_path (Finder com o arquivo
 * selecionado). */
#import <Cocoa/Cocoa.h>
#include "hgui.h"
#include "hgui_internal.h"
#include "error.h"

hg_result hg_open_url(const char* url_utf8) {
    if (!url_utf8) return hg__fail(HG_ERR_INVALID, "hg_open_url: argumento nulo");
    if (!hg__url_has_scheme(url_utf8)) return hg__fail(HG_ERR_INVALID, "hg_open_url: URL sem esquema");
    @autoreleasepool {
        NSString* s = [NSString stringWithUTF8String:url_utf8];
        NSURL* url = s ? [NSURL URLWithString:s] : nil;
        if (!url) return hg__fail(HG_ERR_INVALID, "hg_open_url: URL inválida");
        if (![[NSWorkspace sharedWorkspace] openURL:url]) return hg__fail(HG_ERR_DEVICE, "hg_open_url: NSWorkspace recusou");
    }
    return HG_OK;
}

hg_result hg_reveal_path(const char* path_utf8) {
    if (!path_utf8 || !path_utf8[0]) return hg__fail(HG_ERR_INVALID, "hg_reveal_path: argumento nulo");
    @autoreleasepool {
        NSString* p = [NSString stringWithUTF8String:path_utf8];
        if (!p) return hg__fail(HG_ERR_INVALID, "hg_reveal_path: UTF-8 inválido");
        if (![[NSFileManager defaultManager] fileExistsAtPath:p]) return hg__fail(HG_ERR_INVALID, "hg_reveal_path: caminho não existe");
        [[NSWorkspace sharedWorkspace] activateFileViewerSelectingURLs:@[ [NSURL fileURLWithPath:p] ]];
    }
    return HG_OK;
}
