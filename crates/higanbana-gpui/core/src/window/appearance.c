/* appearance.c — HG_EVENT_APPEARANCE comum às plataformas: só enfileira quando o tema
 * escuro ou o "reduzir movimento" do sistema muda de fato (o Win32 manda WM_SETTINGCHANGE
 * "ImmersiveColorSet" para várias mudanças de cor; o macOS repete a aparência efetiva). */
#include "window.h"

static void push(hg_window* win, int dark, int reduce) {
    win->sys_dark = dark;
    win->sys_reduce_motion = reduce;
    hg_event ev = { .kind = HG_EVENT_APPEARANCE };
    ev.u.appearance.dark = dark;
    ev.u.appearance.reduce_motion = reduce;
    hg_queue_push(&win->events, &ev);
}

void hg__window_appearance_init(hg_window* win) {
    win->sys_dark = hg_system_dark();
    win->sys_reduce_motion = hg_system_reduce_motion();
}

void hg__window_appearance_changed(hg_window* win) {
    int dark = hg_system_dark(), reduce = hg_system_reduce_motion();
    if (dark != win->sys_dark || reduce != win->sys_reduce_motion) push(win, dark, reduce);
}

void hg__window_inject_appearance(hg_window* win, int dark, int reduce_motion) {
    if (win) push(win, dark != 0, reduce_motion != 0);
}
