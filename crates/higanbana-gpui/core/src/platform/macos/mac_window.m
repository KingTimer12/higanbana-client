/* mac_window.m — janela Cocoa: ciclo de vida, bomba de eventos, entrada (mouse, teclado, texto),
 * decorations, comandos, estado e cursor. Equivale a window_win32.c + input.c + decor.c +
 * cursor.c + wait.c do Windows.
 *
 * Tudo roda na thread principal (exigência do AppKit), menos hg_window_wake.
 * Coordenadas: a view é "flipped" (origem no topo, como no Win32); eventos de mouse saem em
 * pontos (= pixels lógicos); width/height da janela em pixels físicos (pontos * backingScale). */
#import <Cocoa/Cocoa.h>
#import <QuartzCore/CAMetalLayer.h>
#import <Carbon/Carbon.h> /* EnableSecureEventInput */
#include "window.h"
#include "error.h"
#include "hgui_internal.h"
#include "mac_keys.h"
#include <math.h>
#include <stdlib.h>
#include <string.h>

/* Ponteiro "fora da janela" (tira hover), igual ao do Windows. */
#define HG_OUTSIDE (-100000.0f)
/* Um entalhe da roda = 48 px lógicos no Rust (SCROLL_STEP): delta preciso (trackpad) em pontos. */
#define HG_POINTS_PER_NOTCH 48.0

static void push(hg_window* win, const hg_event* ev) { hg_queue_push(&win->events, ev); }

static uint32_t mods_from(NSEventModifierFlags f) {
    uint32_t m = 0;
    if (f & NSEventModifierFlagShift) m |= HG_MOD_SHIFT;
    /* Command vira META; na transição também liga CTRL (Cmd+C ainda passa por ev.ctrl). */
    if (f & NSEventModifierFlagCommand) m |= HG_MOD_META | HG_MOD_CTRL;
    if (f & NSEventModifierFlagControl) m |= HG_MOD_CTRL;
    if (f & NSEventModifierFlagOption) m |= HG_MOD_ALT;
    if (f & NSEventModifierFlagCapsLock) m |= HG_MOD_CAPS;
    return m;
}

/* Entrada segura só com campo secreto focado E janela principal: o contador do SO é
 * global, então cada janela liga/desliga uma vez só (secure_on). */
static void sync_secure(hg_window* win) {
    int want = win->text_input == HG_TEXT_INPUT_SECRET && win->active;
    if (want == win->secure_on) return;
    if (want) EnableSecureEventInput();
    else DisableSecureEventInput();
    win->secure_on = want;
}

hg_result hg_window_set_text_input(hg_window* win, hg_text_input mode) {
    if (!win || (unsigned)mode > HG_TEXT_INPUT_SECRET) return hg__fail(HG_ERR_INVALID, "hg_window_set_text_input: argumento inválido");
    win->text_input = mode;
    sync_secure(win);
    return HG_OK;
}

hg_text_input hg_window_text_input(const hg_window* win) { return win ? win->text_input : HG_TEXT_INPUT_NORMAL; }

int hg_keyboard_caps_lock(void) {
    return ([NSEvent modifierFlags] & NSEventModifierFlagCapsLock) != 0;
}

static void push_mouse(hg_window* win, hg_event_kind kind, float x, float y, uint32_t button, uint32_t mods) {
    hg_event ev = { .kind = kind, .mods = mods };
    ev.u.mouse.x = x;
    ev.u.mouse.y = y;
    ev.u.mouse.button = button;
    push(win, &ev);
}

/* ---- Estado da janela -------------------------------------------------- */

static NSWindow* ns_window(const hg_window* win) { return (__bridge NSWindow*)win->nswindow; }

static uint32_t compute_state(const hg_window* win) {
    NSWindow* w = ns_window(win);
    uint32_t s = 0;
    int fullscreen = (w.styleMask & NSWindowStyleMaskFullScreen) != 0;
    if (w.isZoomed && !fullscreen) s |= HG_WINDOW_MAXIMIZED;
    if (w.isMiniaturized) s |= HG_WINDOW_MINIMIZED;
    if (fullscreen) s |= HG_WINDOW_FULLSCREEN;
    if (win->active) s |= HG_WINDOW_FOCUSED;
    if (win->keep_buttons && !fullscreen) s |= HG_WINDOW_NATIVE_BUTTONS;
    return s;
}

static void update_state(hg_window* win) {
    win->fullscreen = (ns_window(win).styleMask & NSWindowStyleMaskFullScreen) != 0;
    uint32_t s = compute_state(win);
    if (s == win->state) return;
    win->state = s;
    hg_event ev = { .kind = HG_EVENT_WINDOW_STATE };
    ev.u.state.flags = s;
    push(win, &ev);
}

/* ---- Posição salva -------------------------------------------------------- */

/* Altura da tela principal: converte entre Cocoa (origem embaixo) e topo-esquerda. */
static CGFloat primary_height(void) {
    NSScreen* s = [NSScreen screens].firstObject;
    return s ? s.frame.size.height : 0;
}

/* Guarda o frame "normal" (sem zoom, tela cheia ou minimizada) para get_placement. */
static void remember_normal_frame(hg_window* win) {
    NSWindow* w = ns_window(win);
    NSRect f = w.frame;
    if (win->zooming) {
        /* Zoom animado: espera chegar ao destino (os quadros do meio não contam). */
        NSRect t = NSMakeRect(win->zoom_target[0], win->zoom_target[1], win->zoom_target[2], win->zoom_target[3]);
        if (!NSEqualRects(f, t)) return;
        win->zooming = 0;
    }
    if (w.isZoomed || w.isMiniaturized || (w.styleMask & NSWindowStyleMaskFullScreen)) return;
    win->normal_frame[0] = f.origin.x;
    win->normal_frame[1] = f.origin.y;
    win->normal_frame[2] = f.size.width;
    win->normal_frame[3] = f.size.height;
}

/* Frame Cocoa da posição pedida, puxado para uma tela visível se a salva sumiu. */
static NSRect frame_for(NSWindow* w, const hg_window_placement* p) {
    NSRect r = NSMakeRect(p->x, primary_height() - p->y - (CGFloat)p->height, p->width, p->height);
    NSScreen* target = nil;
    for (NSScreen* s in [NSScreen screens])
        if (NSIntersectsRect(s.visibleFrame, r)) { target = s; break; }
    if (!target) {
        /* Tela desconectada: centraliza na principal mantendo o tamanho (limitado a ela). */
        target = [NSScreen mainScreen] ?: [NSScreen screens].firstObject;
        NSRect v = target.visibleFrame;
        r.size.width = MIN(r.size.width, v.size.width);
        r.size.height = MIN(r.size.height, v.size.height);
        r.origin.x = NSMidX(v) - r.size.width / 2;
        r.origin.y = NSMidY(v) - r.size.height / 2;
    }
    return [w constrainFrameRect:r toScreen:target];
}

static void apply_placement(hg_window* win, const hg_window_placement* p) {
    NSWindow* w = ns_window(win);
    if (w.isZoomed) [w zoom:nil]; /* o frame normal vale sem zoom */
    [w setFrame:frame_for(w, p) display:YES];
    remember_normal_frame(win);
    if (p->maximized && !w.isZoomed) [w zoom:nil];
}

hg_result hg_window_get_placement(const hg_window* win, hg_window_placement* out) {
    if (!win || !out) return hg__fail(HG_ERR_INVALID, "hg_window_get_placement: argumento nulo");
    NSWindow* w = ns_window(win);
    int fullscreen = (w.styleMask & NSWindowStyleMaskFullScreen) != 0;
    NSRect f = w.frame;
    if (w.isZoomed || w.isMiniaturized || fullscreen)
        f = NSMakeRect(win->normal_frame[0], win->normal_frame[1], win->normal_frame[2], win->normal_frame[3]);
    out->x = (int32_t)lround(f.origin.x);
    out->y = (int32_t)lround(primary_height() - f.origin.y - f.size.height);
    out->width = (uint32_t)lround(f.size.width);
    out->height = (uint32_t)lround(f.size.height);
    out->maximized = w.isZoomed && !fullscreen;
    return HG_OK;
}

hg_result hg_window_set_placement(hg_window* win, const hg_window_placement* p) {
    if (!win || !p || !p->width || !p->height) return hg__fail(HG_ERR_INVALID, "hg_window_set_placement: argumento inválido");
    NSWindow* w = ns_window(win);
    if (w.styleMask & NSWindowStyleMaskFullScreen) {
        /* Só guarda: o macOS restaura o frame dele ao sair da tela cheia. */
        NSRect r = frame_for(w, p);
        win->normal_frame[0] = r.origin.x;
        win->normal_frame[1] = r.origin.y;
        win->normal_frame[2] = r.size.width;
        win->normal_frame[3] = r.size.height;
        return HG_OK;
    }
    @autoreleasepool { apply_placement(win, p); }
    update_state(win);
    return HG_OK;
}

/* ---- Cursor ------------------------------------------------------------- */

static NSCursor* cursor_for(hg_cursor c) {
    switch (c) {
    case HG_CURSOR_HAND:        return [NSCursor pointingHandCursor];
    case HG_CURSOR_IBEAM:       return [NSCursor IBeamCursor];
    case HG_CURSOR_CROSSHAIR:   return [NSCursor crosshairCursor];
    case HG_CURSOR_NOT_ALLOWED: return [NSCursor operationNotAllowedCursor];
    case HG_CURSOR_RESIZE_EW:   return [NSCursor resizeLeftRightCursor];
    case HG_CURSOR_RESIZE_NS:   return [NSCursor resizeUpDownCursor];
    case HG_CURSOR_MOVE:        return [NSCursor openHandCursor];
    default:                    return [NSCursor arrowCursor]; /* WAIT: o macOS não expõe cursor de espera */
    }
}

static void show_cursor(hg_window* win) {
    if (!win->cursor_hidden) return;
    [NSCursor unhide];
    win->cursor_hidden = 0;
}

static void apply_cursor(hg_window* win) {
    if (win->cursor == HG_CURSOR_NONE) {
        if (!win->cursor_hidden) [NSCursor hide];
        win->cursor_hidden = 1;
        return;
    }
    show_cursor(win);
    [cursor_for(win->cursor) set];
}

/* ---- Regiões (decorations) ---------------------------------------------- */

static hg_hit region_at(const hg_window* win, float x, float y) {
    for (uint32_t i = win->region_count; i-- > 0;) {
        const hg_hit_region* r = &win->regions[i];
        if (x >= r->x && y >= r->y && x < r->x + r->w && y < r->y + r->h) return r->kind;
    }
    return HG_HIT_CLIENT;
}

/* Centra os botões nativos na barra do app (a região de arrastar do topo). O AppKit os devolve
 * ao lugar dele a cada layout, então roda de novo depois de cada um
 * (`layoutIfNeeded` da janela), no resize e a cada publicação das regiões. */
static void align_buttons(hg_window* win) {
    NSWindow* w = ns_window(win);
    if (!win->keep_buttons || (w.styleMask & NSWindowStyleMaskFullScreen)) return;
    CGFloat bar = 0;
    for (uint32_t i = 0; i < win->region_count && bar <= 0; i++)
        if (win->regions[i].kind == HG_HIT_CAPTION && win->regions[i].y <= 1) bar = win->regions[i].y + win->regions[i].h;
    NSView* parent = [w standardWindowButton:NSWindowCloseButton].superview;
    NSView* container = parent.superview;
    if (bar <= 0 || !container) return;
    NSRect r = container.frame;
    r.size.height = bar;
    r.origin.y = w.frame.size.height - bar;
    if (!NSEqualRects(container.frame, r)) container.frame = r;
    r = parent.frame;
    r.origin.y = 0;
    r.size.height = bar;
    if (!NSEqualRects(parent.frame, r)) parent.frame = r;
    /* A distância entre eles muda com a versão do macOS: vale a do sistema. */
    CGFloat step = [w standardWindowButton:NSWindowMiniaturizeButton].frame.origin.x -
                   [w standardWindowButton:NSWindowCloseButton].frame.origin.x;
    if (win->button_step <= 0) win->button_step = step > 0 ? step : 20;
    NSWindowButton kinds[] = { NSWindowCloseButton, NSWindowMiniaturizeButton, NSWindowZoomButton };
    for (int i = 0; i < 3; i++) {
        NSButton* b = [w standardWindowButton:kinds[i]];
        NSPoint at = NSMakePoint(16 + win->button_step * i, (bar - b.frame.size.height) / 2);
        if (!NSEqualPoints(b.frame.origin, at)) [b setFrameOrigin:at];
    }
}

/* Duplo clique na barra: o que o usuário escolheu em Ajustes (zoom, minimizar ou nada). */
static void caption_double_click(NSWindow* w) {
    NSString* action = [[NSUserDefaults standardUserDefaults] stringForKey:@"AppleActionOnDoubleClick"];
    if ([action isEqualToString:@"Minimize"]) [w miniaturize:nil];
    else if (![action isEqualToString:@"None"]) [w zoom:nil];
}

/* ---- View --------------------------------------------------------------- */

@interface HGView : NSView <NSTextInputClient>
@property(nonatomic, assign) hg_window* hg;
@end

@implementation HGView {
    NSTrackingArea*            _tracking;
    NSMutableAttributedString* _marked;
    BOOL                       _dragAccepted; /* o arrasto atual traz arquivos */
}

- (instancetype)initWithFrame:(NSRect)frame {
    self = [super initWithFrame:frame];
    if (self) {
        self.wantsLayer = YES;
        self.layerContentsRedrawPolicy = NSViewLayerContentsRedrawDuringViewResize;
        _marked = [[NSMutableAttributedString alloc] init];
    }
    return self;
}

/* Camada de apoio é um CAMetalLayer: o backend Metal (e o WGPU) apresentam nela. */
- (CALayer*)makeBackingLayer {
    CAMetalLayer* layer = [CAMetalLayer layer];
    layer.contentsGravity = kCAGravityTopLeft; /* no resize ao vivo, nada de esticar o quadro antigo */
    layer.needsDisplayOnBoundsChange = NO;
    return layer;
}

- (BOOL)wantsUpdateLayer { return YES; }
- (void)updateLayer {}
- (BOOL)isFlipped { return YES; }
- (BOOL)isOpaque { return YES; }
- (BOOL)acceptsFirstResponder { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent*)event { return YES; }
- (BOOL)mouseDownCanMoveWindow { return NO; }

- (void)syncSize {
    hg_window* win = self.hg;
    if (!win) return;
    CGFloat scale = self.window.backingScaleFactor > 0 ? self.window.backingScaleFactor : 1.0;
    self.layer.contentsScale = scale;
    NSSize sz = self.bounds.size;
    uint32_t w = (uint32_t)lround(sz.width * scale), h = (uint32_t)lround(sz.height * scale);
    int dpi_changed = win->dpi_scale != (float)scale;
    win->dpi_scale = (float)scale;
    if (dpi_changed || w != win->width || h != win->height) hg__window_apply_size(win, w, h);
}

- (void)setFrameSize:(NSSize)size {
    [super setFrameSize:size];
    [self syncSize];
}

- (void)viewDidChangeBackingProperties {
    [super viewDidChangeBackingProperties];
    [self syncSize];
}

/* Tema claro/escuro do sistema mudou (a view herda a aparência do app). */
- (void)viewDidChangeEffectiveAppearance {
    [super viewDidChangeEffectiveAppearance];
    if (self.hg) hg__window_appearance_changed(self.hg);
}

- (void)updateTrackingAreas {
    if (_tracking) [self removeTrackingArea:_tracking];
    NSTrackingAreaOptions opts = NSTrackingMouseMoved | NSTrackingMouseEnteredAndExited | NSTrackingCursorUpdate |
                                 NSTrackingActiveAlways | NSTrackingInVisibleRect;
    _tracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect options:opts owner:self userInfo:nil];
    [self addTrackingArea:_tracking];
    [super updateTrackingAreas];
}

- (NSPoint)pointOf:(NSEvent*)e { return [self convertPoint:e.locationInWindow fromView:nil]; }

/* ---- Arquivos arrastados do Finder -------------------------------------- */
/* Lê os caminhos (UTF-8) do pasteboard do arrasto para a lista da janela; devolve a contagem. */
- (uint32_t)readDrag:(id<NSDraggingInfo>)info {
    hg_window* win = self.hg;
    hg__drop_clear(win);
    NSArray<NSURL*>* urls = [info.draggingPasteboard readObjectsForClasses:@[ [NSURL class] ]
                                                                   options:@{ NSPasteboardURLReadingFileURLsOnlyKey : @YES }];
    for (NSURL* u in urls) {
        const char* p = u.path.UTF8String;
        if (p && p[0]) hg__drop_add(win, p, strlen(p));
    }
    return win->drop.count;
}

- (void)pushDrag:(id<NSDraggingInfo>)info kind:(hg_event_kind)kind {
    NSPoint p = [self convertPoint:info.draggingLocation fromView:nil];
    hg__drop_push(self.hg, kind, (float)p.x, (float)p.y);
}

- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)info {
    _dragAccepted = self.hg && [self readDrag:info] > 0;
    if (!_dragAccepted) return NSDragOperationNone;
    [self pushDrag:info kind:HG_EVENT_FILE_HOVER];
    return NSDragOperationCopy;
}

- (NSDragOperation)draggingUpdated:(id<NSDraggingInfo>)info {
    if (!_dragAccepted || !self.hg) return NSDragOperationNone;
    [self pushDrag:info kind:HG_EVENT_FILE_HOVER]; /* a fila funde hovers seguidos */
    return NSDragOperationCopy;
}

- (void)draggingExited:(id<NSDraggingInfo>)info {
    if (_dragAccepted && self.hg) hg__drop_push(self.hg, HG_EVENT_FILE_LEAVE, 0, 0);
    _dragAccepted = NO;
}

- (BOOL)prepareForDragOperation:(id<NSDraggingInfo>)info { return _dragAccepted; }

- (BOOL)performDragOperation:(id<NSDraggingInfo>)info {
    _dragAccepted = NO;
    if (!self.hg || [self readDrag:info] == 0) return NO;
    [self pushDrag:info kind:HG_EVENT_FILE_DROP];
    return YES;
}

- (void)mouse:(NSEvent*)e kind:(hg_event_kind)kind button:(uint32_t)button {
    if (!self.hg) return;
    NSPoint p = [self pointOf:e];
    push_mouse(self.hg, kind, (float)p.x, (float)p.y, button, mods_from(e.modifierFlags));
}

- (void)mouseMoved:(NSEvent*)e {
    if (self.hg) apply_cursor(self.hg);
    [self mouse:e kind:HG_EVENT_MOUSE_MOVE button:0];
}
- (void)mouseDragged:(NSEvent*)e { [self mouse:e kind:HG_EVENT_MOUSE_MOVE button:0]; }
- (void)rightMouseDragged:(NSEvent*)e { [self mouse:e kind:HG_EVENT_MOUSE_MOVE button:0]; }
- (void)otherMouseDragged:(NSEvent*)e { [self mouse:e kind:HG_EVENT_MOUSE_MOVE button:0]; }
- (void)cursorUpdate:(NSEvent*)e {
    if (self.hg) apply_cursor(self.hg);
}
- (void)mouseEntered:(NSEvent*)e {
    if (self.hg) apply_cursor(self.hg);
}
- (void)mouseExited:(NSEvent*)e {
    hg_window* win = self.hg;
    if (!win) return;
    show_cursor(win);
    push_mouse(win, HG_EVENT_MOUSE_MOVE, HG_OUTSIDE, HG_OUTSIDE, 0, mods_from(e.modifierFlags));
}

- (void)mouseDown:(NSEvent*)e {
    hg_window* win = self.hg;
    if (!win) return;
    NSPoint p = [self pointOf:e];
    /* Região de barra do app: arrasta a janela (como HTCAPTION), sem evento para o app. */
    if (win->custom && region_at(win, (float)p.x, (float)p.y) == HG_HIT_CAPTION) {
        if (e.clickCount == 2) caption_double_click(self.window);
        else [self.window performWindowDragWithEvent:e];
        return;
    }
    [self mouse:e kind:HG_EVENT_MOUSE_DOWN button:0];
}
- (void)mouseUp:(NSEvent*)e { [self mouse:e kind:HG_EVENT_MOUSE_UP button:0]; }
- (void)rightMouseDown:(NSEvent*)e { [self mouse:e kind:HG_EVENT_MOUSE_DOWN button:1]; }
- (void)rightMouseUp:(NSEvent*)e { [self mouse:e kind:HG_EVENT_MOUSE_UP button:1]; }

/* buttonNumber: 2 = meio, 3 = voltar, 4 = avançar (mesma numeração do Windows). */
static uint32_t other_button(NSEvent* e) { return e.buttonNumber >= 2 && e.buttonNumber <= 4 ? (uint32_t)e.buttonNumber : 2; }
- (void)otherMouseDown:(NSEvent*)e { [self mouse:e kind:HG_EVENT_MOUSE_DOWN button:other_button(e)]; }
- (void)otherMouseUp:(NSEvent*)e { [self mouse:e kind:HG_EVENT_MOUSE_UP button:other_button(e)]; }

- (void)scrollWheel:(NSEvent*)e {
    hg_window* win = self.hg;
    if (!win) return;
    double dx = e.scrollingDeltaX, dy = e.scrollingDeltaY;
    if (e.hasPreciseScrollingDeltas) { dx /= HG_POINTS_PER_NOTCH; dy /= HG_POINTS_PER_NOTCH; }
    if (dx == 0 && dy == 0) return;
    hg_event ev = { .kind = HG_EVENT_SCROLL, .mods = mods_from(e.modifierFlags) };
    ev.u.scroll.dx = (float)dx;
    ev.u.scroll.dy = (float)dy;
    push(win, &ev);
}

/* ---- Teclado ------------------------------------------------------------ */

/* `charactersIgnoringModifiers` e `isARepeat` só existem em KeyDown/KeyUp: num FlagsChanged
 * (modificador sozinho) o AppKit lança exceção, que atravessaria o Rust e abortaria o app. */
static BOOL is_key_event(NSEvent* e) {
    return e.type == NSEventTypeKeyDown || e.type == NSEventTypeKeyUp;
}

static uint32_t ascii_of(NSEvent* e) {
    if (!is_key_event(e)) return 0;
    NSString* s = e.charactersIgnoringModifiers;
    if (s.length != 1) return 0;
    unichar c = [s characterAtIndex:0];
    return c < 0x80 ? c : 0;
}

- (void)key:(NSEvent*)e kind:(hg_event_kind)kind {
    hg_event ev = { .kind = kind, .mods = mods_from(e.modifierFlags) };
    ev.u.key.key = hg__mac_vk(e.keyCode, ascii_of(e));
    ev.u.key.repeat = kind == HG_EVENT_KEY_DOWN && is_key_event(e) && e.isARepeat;
    push(self.hg, &ev);
}

- (void)keyDown:(NSEvent*)e {
    if (!self.hg) return;
    [self key:e kind:HG_EVENT_KEY_DOWN];
    /* Com Cmd/Ctrl é atalho: sem texto (no Windows o WM_CHAR viraria controle e seria filtrado). */
    if (e.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagControl)) return;
    [self interpretKeyEvents:@[ e ]]; /* teclas mortas e IME chegam em insertText: */
}

- (void)keyUp:(NSEvent*)e {
    if (self.hg) [self key:e kind:HG_EVENT_KEY_UP];
}

/* Modificadores sozinhos: KEY_DOWN/KEY_UP com o VK de Shift/Ctrl/Alt/Win, como no Windows. */
- (void)flagsChanged:(NSEvent*)e {
    hg_window* win = self.hg;
    if (!win) return;
    NSEventModifierFlags bit;
    switch (e.keyCode) {
    case 0x38: case 0x3C: bit = NSEventModifierFlagShift; break;
    case 0x3B: case 0x3E: bit = NSEventModifierFlagControl; break;
    case 0x3A: case 0x3D: bit = NSEventModifierFlagOption; break;
    case 0x37: case 0x36: bit = NSEventModifierFlagCommand; break;
    case 0x39:            bit = NSEventModifierFlagCapsLock; break;
    default: return;
    }
    [self key:e kind:(e.modifierFlags & bit) ? HG_EVENT_KEY_DOWN : HG_EVENT_KEY_UP];
}

/* Cmd+<tecla> que o menu não tratou: entrega como tecla comum (Cmd+C etc. viram Ctrl+C). */
- (BOOL)performKeyEquivalent:(NSEvent*)e {
    if (!self.hg || self.window.firstResponder != self) return NO;
    if (!(e.modifierFlags & NSEventModifierFlagCommand)) return NO;
    if ([[NSApp mainMenu] performKeyEquivalent:e]) return YES;
    [self keyDown:e];
    return YES;
}

/* ---- NSTextInputClient (texto, teclas mortas, IME sem pré-edição na tela) ---- */

static NSString* plain(id s) { return [s isKindOfClass:[NSAttributedString class]] ? [s string] : s; }

- (void)insertText:(id)string replacementRange:(NSRange)range {
    hg_window* win = self.hg;
    [_marked deleteCharactersInRange:NSMakeRange(0, _marked.length)];
    if (!win) return;
    NSString* s = plain(string);
    NSUInteger n = s.length;
    uint32_t mods = mods_from(NSEvent.modifierFlags);
    for (NSUInteger i = 0; i < n; i++) {
        uint32_t cp = [s characterAtIndex:i];
        if (cp >= 0xD800 && cp <= 0xDBFF && i + 1 < n) {
            uint32_t lo = [s characterAtIndex:i + 1];
            if (lo >= 0xDC00 && lo <= 0xDFFF) {
                cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                i++;
            }
        }
        if ((cp < 0x20 && cp != '\t' && cp != '\r') || cp == 0x7F) continue;
        if (cp >= 0xF700 && cp <= 0xF8FF) continue; /* teclas de função (setas, F1...) */
        hg_event ev = { .kind = HG_EVENT_CHAR, .mods = mods };
        ev.u.text.codepoint = cp;
        push(win, &ev);
    }
}

- (void)doCommandBySelector:(SEL)selector {} /* setas, Enter, Backspace: já foram KEY_DOWN */

- (void)setMarkedText:(id)string selectedRange:(NSRange)sel replacementRange:(NSRange)rep {
    NSString* s = plain(string);
    [_marked setAttributedString:[[NSAttributedString alloc] initWithString:s ?: @""]];
}
- (void)unmarkText { [_marked deleteCharactersInRange:NSMakeRange(0, _marked.length)]; }
- (BOOL)hasMarkedText { return _marked.length > 0; }
- (NSRange)markedRange { return _marked.length ? NSMakeRange(0, _marked.length) : NSMakeRange(NSNotFound, 0); }
- (NSRange)selectedRange { return NSMakeRange(NSNotFound, 0); }
- (NSArray<NSAttributedStringKey>*)validAttributesForMarkedText { return @[]; }
- (NSAttributedString*)attributedSubstringForProposedRange:(NSRange)r actualRange:(NSRangePointer)actual { return nil; }
- (NSUInteger)characterIndexForPoint:(NSPoint)p { return NSNotFound; }
- (NSRect)firstRectForCharacterRange:(NSRange)r actualRange:(NSRangePointer)actual {
    /* Sem posição do cursor de texto: a janela do IME abre no canto da janela. */
    NSRect frame = self.window.frame;
    return NSMakeRect(frame.origin.x, frame.origin.y, 0, 0);
}
@end

/* ---- NSWindow ----------------------------------------------------------- */

@interface HGWindow : NSWindow <NSWindowDelegate>
@property(nonatomic, assign) hg_window* hg;
@end

@implementation HGWindow
- (BOOL)canBecomeKeyWindow { return YES; }
- (BOOL)canBecomeMainWindow { return YES; }

- (BOOL)windowShouldClose:(NSWindow*)sender {
    if (self.hg) {
        hg_event ev = { .kind = HG_EVENT_CLOSE };
        push(self.hg, &ev);
    }
    return NO; /* o app decide quando destruir */
}
- (void)focusChanged:(BOOL)active {
    if (!self.hg) return;
    self.hg->active = active;
    sync_secure(self.hg);
    update_state(self.hg);
}
/* O ciclo de exibição do AppKit passa por aqui: por último, os botões voltam à barra do app. */
- (void)layoutIfNeeded {
    [super layoutIfNeeded];
    if (self.hg) align_buttons(self.hg);
}
- (void)windowDidBecomeKey:(NSNotification*)n { [self focusChanged:YES]; }
- (void)windowDidResignKey:(NSNotification*)n { [self focusChanged:NO]; }
- (void)refreshState {
    if (self.hg) update_state(self.hg);
}
- (void)windowDidMiniaturize:(NSNotification*)n { [self refreshState]; }
- (void)windowDidDeminiaturize:(NSNotification*)n { [self refreshState]; }
- (void)windowDidResize:(NSNotification*)n {
    if (self.hg) {
        remember_normal_frame(self.hg);
        align_buttons(self.hg);
    }
    [self refreshState];
}
/* Antes de cada zoom (botão verde, duplo clique, [w zoom:]): o frame atual ainda é o normal
 * se não havia zoom; os resize/move até o destino não o sobrescrevem. */
- (BOOL)windowShouldZoom:(NSWindow*)window toFrame:(NSRect)frame {
    hg_window* win = self.hg;
    if (!win) return YES;
    remember_normal_frame(win);
    win->zooming = 1;
    win->zoom_target[0] = frame.origin.x;
    win->zoom_target[1] = frame.origin.y;
    win->zoom_target[2] = frame.size.width;
    win->zoom_target[3] = frame.size.height;
    return YES;
}
- (void)windowDidMove:(NSNotification*)n {
    if (self.hg) remember_normal_frame(self.hg);
}
- (void)windowDidEnterFullScreen:(NSNotification*)n { [self refreshState]; }
/* Voltou a aparecer (descoberta, outro Space, mostrada pela 1ª vez): os quadros de quando
 * estava oculta não foram à tela, então pede um novo com um RESIZE do mesmo tamanho. */
- (void)windowDidChangeOcclusionState:(NSNotification*)n {
    hg_window* win = self.hg;
    if (!win || !(self.occlusionState & NSWindowOcclusionStateVisible)) return;
    hg_event ev = { .kind = HG_EVENT_RESIZE };
    ev.u.resize.width = win->width;
    ev.u.resize.height = win->height;
    ev.u.resize.dpi_scale = win->dpi_scale;
    push(win, &ev);
}
- (void)windowDidExitFullScreen:(NSNotification*)n {
    if (self.hg) align_buttons(self.hg);
    [self refreshState];
}
@end

/* ---- NSApplication ------------------------------------------------------ */

@interface HGAppDelegate : NSObject <NSApplicationDelegate>
@end

@implementation HGAppDelegate
/* Cmd+Q / Sair: vira HG_EVENT_CLOSE em cada janela; o app decide (como o WM_CLOSE). */
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication*)app {
    for (NSWindow* w in app.windows) {
        if (![w isKindOfClass:[HGWindow class]] || !((HGWindow*)w).hg) continue;
        hg_event ev = { .kind = HG_EVENT_CLOSE };
        push(((HGWindow*)w).hg, &ev);
    }
    return NSTerminateCancel;
}
@end

static HGAppDelegate* g_app_delegate;

/* Alguém está despachando eventos (`pump`), com janela aberta. */
static int g_pumping;

/* O laço é nosso (`pump`), não o `[NSApp run]`, então o AppKit diria que o app não está rodando.
 * Quem abre um painel como sheet pergunta isso antes (o `rfd` cai no modo que bloqueia, ou entra
 * em pânico fora da thread principal), e a resposta certa é sim: há quem despache os eventos. */
@interface HGApplication : NSApplication
@end

@implementation HGApplication
- (BOOL)isRunning { return g_pumping || [super isRunning]; }
@end

static void build_menu(void) {
    NSMenu* bar = [[NSMenu alloc] init];
    NSMenuItem* app_item = [[NSMenuItem alloc] init];
    [bar addItem:app_item];
    NSMenu* app_menu = [[NSMenu alloc] init];
    NSString* name = [[NSProcessInfo processInfo] processName];
    [app_menu addItemWithTitle:[@"Ocultar " stringByAppendingString:name] action:@selector(hide:) keyEquivalent:@"h"];
    NSMenuItem* others = [app_menu addItemWithTitle:@"Ocultar Outros" action:@selector(hideOtherApplications:)
                                      keyEquivalent:@"h"];
    others.keyEquivalentModifierMask = NSEventModifierFlagCommand | NSEventModifierFlagOption;
    [app_menu addItem:[NSMenuItem separatorItem]];
    [app_menu addItemWithTitle:[@"Encerrar " stringByAppendingString:name] action:@selector(terminate:) keyEquivalent:@"q"];
    app_item.submenu = app_menu;
    NSApp.mainMenu = bar;
}

static void ensure_app(void) {
    static int done;
    if (done) return;
    done = 1;
    [HGApplication sharedApplication];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    g_app_delegate = [[HGAppDelegate alloc] init];
    NSApp.delegate = g_app_delegate;
    if (!NSApp.mainMenu) build_menu();
    [NSApp finishLaunching];
    [NSApp activateIgnoringOtherApps:YES];
}

/* ---- API: ciclo de vida -------------------------------------------------- */

/* Ícone do app no Dock (o macOS não tem ícone por janela): RGBA8 sem pré-multiplicar. */
static void set_app_icon(const uint8_t* rgba, uint32_t w, uint32_t h) {
    NSBitmapImageRep* rep = [[NSBitmapImageRep alloc]
        initWithBitmapDataPlanes:NULL pixelsWide:w pixelsHigh:h bitsPerSample:8 samplesPerPixel:4
                        hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace
                    bitmapFormat:NSBitmapFormatAlphaNonpremultiplied bytesPerRow:(NSInteger)w * 4 bitsPerPixel:32];
    if (!rep || !rep.bitmapData) return;
    memcpy(rep.bitmapData, rgba, (size_t)w * h * 4);
    NSImage* img = [[NSImage alloc] initWithSize:NSMakeSize(w, h)];
    [img addRepresentation:rep];
    NSApp.applicationIconImage = img;
}

hg_result hg_window_set_title(hg_window* win, const char* title_utf8) {
    if (!win || !title_utf8) return hg__fail(HG_ERR_INVALID, "hg_window_set_title: argumento nulo");
    @autoreleasepool {
        NSString* t = [NSString stringWithUTF8String:title_utf8];
        if (!t) return hg__fail(HG_ERR_INVALID, "hg_window_set_title: UTF-8 inválido");
        ns_window(win).title = t;
    }
    return HG_OK;
}

static HGView* view_of(const hg_window* win) { return (__bridge HGView*)win->hwnd; }

hg_result hg_window_create(hg_context* ctx, const hg_window_desc* desc, hg_window** out) {
    if (!ctx || !desc || !out) return hg__fail(HG_ERR_INVALID, "hg_window_create: argumento nulo");
    *out = NULL;
    if (![NSThread isMainThread]) return hg__fail(HG_ERR_INVALID, "hg_window_create: no macOS só na thread principal");
    @autoreleasepool {
        ensure_app();
        NSWindowStyleMask style = NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable;
        if (desc->resizable) style |= NSWindowStyleMaskResizable;
        NSRect rect = NSMakeRect(0, 0, desc->width ? desc->width : 1, desc->height ? desc->height : 1);
        HGWindow* w = [[HGWindow alloc] initWithContentRect:rect styleMask:style backing:NSBackingStoreBuffered defer:NO];
        if (!w) return hg__fail(HG_ERR_DEVICE, "hg_window_create: NSWindow falhou");
        w.releasedWhenClosed = NO;
        w.delegate = w;
        w.acceptsMouseMovedEvents = YES;
        w.collectionBehavior |= NSWindowCollectionBehaviorFullScreenPrimary;
        NSString* title = desc->title_utf8 ? [NSString stringWithUTF8String:desc->title_utf8] : nil;
        w.title = title ?: @"";
        if (!desc->resizable) [[w standardWindowButton:NSWindowZoomButton] setEnabled:NO];
        if (desc->icon_rgba && desc->icon_width && desc->icon_height)
            set_app_icon(desc->icon_rgba, desc->icon_width, desc->icon_height);
        /* desc->app_id: sem equivalente em tempo de execução (bundle id do Info.plist). */

        HGView* v = [[HGView alloc] initWithFrame:rect];
        w.contentView = v;
        [v registerForDraggedTypes:@[ NSPasteboardTypeFileURL ]];
        [w makeFirstResponder:v];
        if (!desc->placement || !desc->placement->width || !desc->placement->height) [w center];

        hg_window* win = calloc(1, sizeof *win);
        if (!win) return hg__fail(HG_ERR_OOM, "hg_window_create: sem memória");
        win->ctx = ctx;
        win->nswindow = (void*)CFBridgingRetain(w);
        win->hwnd = (__bridge void*)v; /* a janela segura a view */
        win->dpi_scale = (float)(w.backingScaleFactor > 0 ? w.backingScaleFactor : 1.0);
        v.layer.contentsScale = win->dpi_scale;
        win->width = (uint32_t)lround(v.bounds.size.width * win->dpi_scale);
        win->height = (uint32_t)lround(v.bounds.size.height * win->dpi_scale);
        remember_normal_frame(win);
        /* Posição salva antes de mostrar; tamanho e escala reais vêm no syncSize abaixo. */
        if (desc->placement && desc->placement->width && desc->placement->height) apply_placement(win, desc->placement);

        [w makeKeyAndOrderFront:nil];
        hg_result r = ctx->backend->attach(ctx, win);
        if (r != HG_OK) {
            [w orderOut:nil];
            CFBridgingRelease(win->nswindow);
            free(win);
            return r;
        }
        /* Ponteiros só depois do attach: resize antes disso não toca no backend. */
        w.hg = win;
        v.hg = win;
        [v syncSize]; /* a escala pode ter mudado ao ir para a tela */
        win->events.count = 0;
        win->events.head = 0; /* o RESIZE da criação não interessa (o app já sabe o tamanho) */
        win->active = w.isKeyWindow;
        win->state = compute_state(win);
        hg__window_appearance_init(win);
        /* "Reduzir movimento" não passa pela aparência: notificação própria do NSWorkspace. */
        __weak HGWindow* weak = w;
        id obs = [[NSWorkspace sharedWorkspace].notificationCenter
            addObserverForName:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification object:nil
                         queue:nil usingBlock:^(NSNotification* n) {
                             (void)n;
                             HGWindow* s = weak;
                             if (s.hg) hg__window_appearance_changed(s.hg);
                         }];
        win->motion_observer = (void*)CFBridgingRetain(obs);
        win->next = ctx->windows;
        ctx->windows = win;
        *out = win;
    }
    return HG_OK;
}

/* No macOS a view não muda de backend para backend: nada a recriar (só o Windows/GL precisa). */
hg_result hg__window_recreate_hwnd(hg_window* win) {
    (void)win;
    return HG_OK;
}

void hg_window_destroy(hg_window* win) {
    if (!win) return;
    @autoreleasepool {
        HGWindow* w = (__bridge HGWindow*)win->nswindow;
        win->text_input = HG_TEXT_INPUT_NORMAL;
        sync_secure(win); /* nunca deixar a entrada segura ligada depois de fechar */
        if (win->motion_observer) {
            [[NSWorkspace sharedWorkspace].notificationCenter removeObserver:CFBridgingRelease(win->motion_observer)];
            win->motion_observer = NULL;
        }
        w.hg = NULL;
        view_of(win).hg = NULL;
        for (hg_window** p = &win->ctx->windows; *p; p = &(*p)->next)
            if (*p == win) { *p = win->next; break; }
        if (!win->ctx->windows) g_pumping = 0;
        win->ctx->backend->detach(win->ctx, win);
        show_cursor(win);
        w.delegate = nil;
        [w orderOut:nil];
        [w close];
        CFBridgingRelease(win->nswindow);
    }
    free(win->regions);
    hg__drop_free(win);
    free(win);
}

void hg__window_apply_size(hg_window* win, uint32_t width, uint32_t height) {
    win->width = width;
    win->height = height;
    if (width > 0 && height > 0 && win->surface) win->ctx->backend->resize(win, width, height);
    hg_event ev = { .kind = HG_EVENT_RESIZE };
    ev.u.resize.width = width;
    ev.u.resize.height = height;
    ev.u.resize.dpi_scale = win->dpi_scale;
    push(win, &ev);
}

/* ---- API: eventos ------------------------------------------------------- */

static void drain_wake(hg_window* win) {
    if (atomic_exchange(&win->wake_pending, 0)) {
        hg_event ev = { .kind = HG_EVENT_WAKE };
        push(win, &ev);
    }
}

/* Despacha eventos do AppKit até `win` ter algo na fila ou `until` passar (nil = não espera). */
static void pump(hg_window* win, NSDate* until) {
    g_pumping = 1;
    drain_wake(win);
    while (win->events.count == 0) {
        @autoreleasepool {
            NSEvent* e = [NSApp nextEventMatchingMask:NSEventMaskAny
                                            untilDate:until ?: [NSDate distantPast]
                                               inMode:NSDefaultRunLoopMode
                                              dequeue:YES];
            if (!e) return;
            /* Exceção ObjC não pode subir até o Rust (aborta o processo): perde o evento e segue. */
            @try {
                [NSApp sendEvent:e];
            } @catch (NSException* x) {
                NSLog(@"higanbana-gpui: exceção ao tratar %@: %@", e, x);
            }
        }
        drain_wake(win);
    }
}

int hg_window_poll_event(hg_window* win, hg_event* out) {
    if (!win || !out) return 0;
    pump(win, nil);
    return hg_queue_pop(&win->events, out);
}

hg_result hg_window_wait_event(hg_window* win, hg_event* out) {
    if (!win || !out) return hg__fail(HG_ERR_INVALID, "hg_window_wait_event: argumento nulo");
    while (win->events.count == 0) pump(win, [NSDate distantFuture]);
    hg_queue_pop(&win->events, out);
    return HG_OK;
}

hg_result hg_window_wait_event_timeout(hg_window* win, uint32_t timeout_ms, hg_event* out) {
    if (!win || !out) return hg__fail(HG_ERR_INVALID, "hg_window_wait_event_timeout: argumento nulo");
    NSDate* deadline = [NSDate dateWithTimeIntervalSinceNow:timeout_ms / 1000.0];
    pump(win, deadline);
    if (hg_queue_pop(&win->events, out)) return HG_OK;
    out->kind = HG_EVENT_NONE;
    return HG_OK;
}

void hg_window_wake(hg_window* win) {
    if (!win) return;
    atomic_store(&win->wake_pending, 1);
    /* postEvent pode ser chamado de qualquer thread: só tira o laço do nextEventMatchingMask. */
    @autoreleasepool {
        NSEvent* e = [NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0
                                       timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0];
        [NSApp postEvent:e atStart:NO];
    }
}

float hg_window_dpi_scale(const hg_window* win) { return win ? win->dpi_scale : 1.0f; }

int hg__window_minimized(const hg_window* win) { return ns_window(win).isMiniaturized; }

void hg__window_inject_resize(hg_window* win, uint32_t width, uint32_t height) {
    hg__window_apply_size(win, width, height);
}

void hg__window_request_close(hg_window* win) {
    hg_event ev = { .kind = HG_EVENT_CLOSE };
    push(win, &ev);
}

hg_result hg__window_read_pixel(hg_window* win, uint32_t x, uint32_t y, uint32_t* out_bgra) {
    if (!win || !out_bgra || x >= win->width || y >= win->height)
        return hg__fail(HG_ERR_INVALID, "read_pixel: fora da janela");
    return win->ctx->backend->read_pixel(win, x, y, out_bgra);
}

hg_result hg_window_set_min_size(hg_window* win, float width, float height) {
    if (!win || !(width >= 0) || !(height >= 0)) return hg__fail(HG_ERR_INVALID, "hg_window_set_min_size: argumento inválido");
    win->min_w = width;
    win->min_h = height;
    ns_window(win).contentMinSize = NSMakeSize(width > 1 ? width : 1, height > 1 ? height : 1);
    return HG_OK;
}

/* ---- API: decorations e comandos ----------------------------------------- */

hg_result hg_window_set_decorations(hg_window* win, int custom) {
    if (!win) return hg__fail(HG_ERR_INVALID, "set_decorations: janela nula");
    win->custom = custom != 0;
    win->keep_buttons = custom == 2;
    NSWindow* w = ns_window(win);
    /* Barra própria: conteúdo até o topo, barra nativa transparente e sem os botões
     * (o app desenha os dele, salvo com custom == 2); bordas, sombra, cantos e tela cheia continuam do sistema. */
    if (win->custom) w.styleMask |= NSWindowStyleMaskFullSizeContentView;
    else w.styleMask &= ~NSWindowStyleMaskFullSizeContentView;
    w.titlebarAppearsTransparent = win->custom;
    w.titleVisibility = win->custom ? NSWindowTitleHidden : NSWindowTitleVisible;
    NSWindowButton buttons[] = { NSWindowCloseButton, NSWindowMiniaturizeButton, NSWindowZoomButton };
    for (int i = 0; i < 3; i++) [w standardWindowButton:buttons[i]].hidden = win->custom && !win->keep_buttons;
    align_buttons(win);
    update_state(win);
    return HG_OK;
}

hg_result hg_window_set_hit_regions(hg_window* win, const hg_hit_region* regions, uint32_t count) {
    if (!win || (count && !regions)) return hg__fail(HG_ERR_INVALID, "set_hit_regions: argumento nulo");
    if (count > win->region_cap) {
        hg_hit_region* grown = realloc(win->regions, sizeof *grown * count);
        if (!grown) return hg__fail(HG_ERR_OOM, "set_hit_regions: sem memória");
        win->regions = grown;
        win->region_cap = count;
    }
    if (count) memcpy(win->regions, regions, sizeof *regions * count);
    win->region_count = count;
    align_buttons(win);
    return HG_OK;
}

hg_result hg_window_command(hg_window* win, hg_window_cmd cmd) {
    if (!win) return hg__fail(HG_ERR_INVALID, "window_command: janela nula");
    NSWindow* w = ns_window(win);
    int fullscreen = (w.styleMask & NSWindowStyleMaskFullScreen) != 0;
    switch (cmd) {
    case HG_WINDOW_MINIMIZE: [w miniaturize:nil]; break;
    case HG_WINDOW_MAXIMIZE: if (!w.isZoomed) [w zoom:nil]; break;
    case HG_WINDOW_RESTORE:
        if (w.isMiniaturized) [w deminiaturize:nil];
        else if (fullscreen) [w toggleFullScreen:nil];
        else if (w.isZoomed) [w zoom:nil];
        break;
    case HG_WINDOW_TOGGLE_MAXIMIZE: [w zoom:nil]; break;
    case HG_WINDOW_CLOSE: hg__window_request_close(win); break;
    /* A tela cheia do macOS anima em outro Space; o estado chega em windowDidEnter/ExitFullScreen. */
    case HG_WINDOW_ENTER_FULLSCREEN: if (!fullscreen) [w toggleFullScreen:nil]; break;
    case HG_WINDOW_EXIT_FULLSCREEN: if (fullscreen) [w toggleFullScreen:nil]; break;
    default: return hg__fail(HG_ERR_INVALID, "window_command: comando desconhecido");
    }
    update_state(win);
    return HG_OK;
}

uint32_t hg_window_state(const hg_window* win) { return win ? compute_state(win) : 0; }

/* ---- API: cursor --------------------------------------------------------- */

hg_result hg_window_set_cursor(hg_window* win, hg_cursor cursor) {
    if (!win || (unsigned)cursor > HG_CURSOR_NONE) return hg__fail(HG_ERR_INVALID, "hg_window_set_cursor: argumento inválido");
    if (win->cursor == cursor) return HG_OK;
    win->cursor = cursor;
    /* Aplica já se o mouse está sobre a área cliente. */
    HGView* v = view_of(win);
    NSPoint p = [v convertPoint:v.window.mouseLocationOutsideOfEventStream fromView:nil];
    if (v.window.isKeyWindow && NSPointInRect(p, v.bounds)) apply_cursor(win);
    return HG_OK;
}

hg_cursor hg_window_cursor(const hg_window* win) { return win ? win->cursor : HG_CURSOR_ARROW; }
