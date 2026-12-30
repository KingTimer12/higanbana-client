/* mac_system.m — preferências do sistema (movimento reduzido, tema). */
#import <Cocoa/Cocoa.h>
#include "hgui.h"

int hg_system_reduce_motion(void) {
    @autoreleasepool {
        return [[NSWorkspace sharedWorkspace] accessibilityDisplayShouldReduceMotion] ? 1 : 0;
    }
}

int hg_system_dark(void) {
    @autoreleasepool {
        /* Com o NSApp de pé: aparência efetiva do app (segue o sistema, já que o core não
         * fixa NSApp.appearance). Antes dele: a preferência global. */
        if (NSApp) {
            NSAppearanceName m = [NSApp.effectiveAppearance
                bestMatchFromAppearancesWithNames:@[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ]];
            return [m isEqualToString:NSAppearanceNameDarkAqua] ? 1 : 0;
        }
        NSString* style = [[NSUserDefaults standardUserDefaults] stringForKey:@"AppleInterfaceStyle"];
        /* No claro a chave não existe: mensagem a nil devolve 0, que é NSOrderedSame. */
        return style && [style caseInsensitiveCompare:@"Dark"] == NSOrderedSame ? 1 : 0;
    }
}
