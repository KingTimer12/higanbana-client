/* mac_system.m — preferências do sistema (movimento reduzido, tema). */
#import <Cocoa/Cocoa.h>
#include "hgui.h"

int hg_system_reduce_motion(void) {
    @autoreleasepool {
        return [[NSWorkspace sharedWorkspace] accessibilityDisplayShouldReduceMotion] ? 1 : 0;
    }
}
