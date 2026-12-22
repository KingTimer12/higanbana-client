//! Keystroke (parser, comparação, texto) e despacho do mapa de teclas da janela.
use super::keystroke::{Keystroke, KeystrokeError};
use crate::layout::FakeMeasurer;
use crate::prelude::*;
use crate::{size, EventCx, Key, KeyEvent, Modifiers, TextStyle, Tree};
use std::rc::Rc;

fn ks(s: &str, mac: bool) -> Keystroke {
    Keystroke::parse_for(s, mac).unwrap()
}

fn mods(ctrl: bool, alt: bool, shift: bool, meta: bool) -> Modifiers {
    Modifiers { ctrl, alt, shift, meta, caps_lock: false }
}

#[test]
fn parse_modifiers_aliases_and_keys() {
    let k = ks("Cmd-Shift-K", true);
    assert_eq!((k.key, k.meta, k.ctrl, k.shift, k.alt), (Key::Char('k'), true, false, true, false));
    let k = ks("cmd-shift-k", false);
    assert!(k.ctrl && !k.meta, "cmd vira ctrl fora do macOS");
    assert_eq!(ks("command-a", true), ks("cmd-a", true));
    assert_eq!(ks("option-x", true), ks("alt-x", true));
    assert_eq!(ks("super-x", false), ks("win-x", false));
    assert!(ks("meta-x", false).meta);
    assert_eq!(ks("esc", false).key, Key::Escape);
    assert_eq!(ks("escape", false).key, Key::Escape);
    assert_eq!(ks("f5", false).key, Key::F(5));
    assert_eq!(ks("f24", false).key, Key::F(24));
    assert_eq!(ks("pagedown", false).key, Key::PageDown);
    assert_eq!(ks("insert", false).key, Key::Insert);
    assert_eq!(ks("7", false).key, Key::Char('7'));
    assert_eq!(ks("ctrl-/", false).key, Key::Other(0xBF));
    assert_eq!(ks("ctrl-,", false).key, Key::Other(0xBC));
    assert_eq!(ks("ctrl-.", false).key, Key::Other(0xBE));
    let minus = ks("ctrl--", false);
    assert!(minus.ctrl && minus.key == Key::Other(0xBD));
    assert_eq!(ks("-", false).key, Key::Other(0xBD));
    assert!(!ks("shift-f5", false).has_modifier(), "shift sozinho não conta");
    assert!(ks("alt-f5", false).has_modifier());
}

#[test]
fn parse_rejects_invalid() {
    assert_eq!(Keystroke::parse(""), Err(KeystrokeError::Empty));
    assert_eq!(Keystroke::parse("ctrl-shift"), Err(KeystrokeError::MissingKey));
    assert_eq!(Keystroke::parse("a-b"), Err(KeystrokeError::MultipleKeys));
    assert!(matches!(Keystroke::parse("ctrl-foo"), Err(KeystrokeError::UnknownToken(_))));
    assert!(matches!(Keystroke::parse("f25"), Err(KeystrokeError::UnknownToken(_))));
    assert!(matches!(Keystroke::parse("f0"), Err(KeystrokeError::UnknownToken(_))));
    assert!(Keystroke::parse("ctrl--k").is_err());
    assert!(matches!(Keystroke::parse("hyper-k"), Err(KeystrokeError::UnknownToken(_))));
}

#[test]
fn matches_exact_modifiers_ignoring_caps_lock() {
    let k = ks("ctrl-shift-k", false);
    let mut m = mods(true, false, true, false);
    assert!(k.matches_for(&KeyEvent::new(Key::Char('k'), m), false));
    m.caps_lock = true;
    assert!(k.matches_for(&KeyEvent::new(Key::Char('k'), m), false), "caps lock não importa");
    assert!(!k.matches_for(&KeyEvent::new(Key::Char('k'), mods(true, false, false, false)), false), "falta shift");
    assert!(!k.matches_for(&KeyEvent::new(Key::Char('k'), mods(true, true, true, false)), false), "alt a mais");
    assert!(!k.matches_for(&KeyEvent::new(Key::Char('j'), mods(true, false, true, false)), false));
}

#[test]
fn macos_cmd_and_ctrl_are_distinct() {
    // Cmd no macOS chega como ctrl + meta (transição); Control físico só como ctrl.
    let cmd_x = KeyEvent::new(Key::Char('x'), mods(true, false, false, true));
    let ctrl_x = KeyEvent::new(Key::Char('x'), mods(true, false, false, false));
    assert!(ks("cmd-x", true).matches_for(&cmd_x, true));
    assert!(!ks("ctrl-x", true).matches_for(&cmd_x, true));
    assert!(ks("ctrl-x", true).matches_for(&ctrl_x, true));
    assert!(!ks("cmd-x", true).matches_for(&ctrl_x, true));
    // Fora do macOS cmd = ctrl.
    let win_ctrl_x = KeyEvent::new(Key::Char('x'), mods(true, false, false, false));
    assert!(ks("cmd-x", false).matches_for(&win_ctrl_x, false));
    assert!(ks("ctrl-x", false).matches_for(&win_ctrl_x, false));
    // O helper de teste da plataforma casa com "cmd-x" na plataforma atual.
    assert!(Keystroke::parse("cmd-x").unwrap().matches(&KeyEvent::new(Key::Char('x'), Modifiers::platform_command())));
}

#[test]
fn display_per_platform() {
    assert_eq!(ks("cmd-shift-k", true).display_for(true), "⇧⌘K");
    assert_eq!(ks("cmd-shift-k", false).display_for(false), "Ctrl+Shift+K");
    assert_eq!(ks("ctrl-alt-delete", false).display_for(false), "Ctrl+Alt+Delete");
    assert_eq!(ks("ctrl-alt-k", true).display_for(true), "⌃⌥K");
    assert_eq!(ks("f5", false).display_for(false), "F5");
    assert_eq!(ks("cmd-/", true).display_for(true), "⌘/");
    assert_eq!(ks("shift-pagedown", false).display_for(false), "Shift+Page Down");
    assert_eq!(ks("cmd-enter", true).display_for(true), "⌘↩");
    assert_eq!(ks("win-e", false).display_for(false), "Win+E");
}

#[derive(Default)]
struct V {
    log: Vec<&'static str>,
}

fn tree(stop_in_field: bool) -> Tree<V> {
    let field = div().id("field").focusable().w(50.0).h(20.0).on_key_down(move |v: &mut V, _, cx| {
        v.log.push("field");
        if stop_in_field {
            cx.stop_propagation();
        }
    });
    let mut t = Tree::new();
    t.rebuild(div().child(field), &TextStyle::default(), size(200.0, 200.0), &mut FakeMeasurer);
    let mut cx = EventCx::default();
    cx.focus("field");
    t.apply_focus(cx.focus.unwrap());
    t
}

fn press(t: &mut Tree<V>, v: &mut V, s: &str) -> bool {
    let k = Keystroke::parse(s).unwrap();
    let m = Modifiers { ctrl: k.ctrl || (cfg!(target_os = "macos") && k.meta), alt: k.alt, shift: k.shift, meta: k.meta, caps_lock: false };
    t.key_down(&KeyEvent::new(k.key, m), v, &mut EventCx::default())
}

fn bind(t: &mut Tree<V>, s: &str, tag: &'static str) {
    t.keymap.bind(Keystroke::parse(s).unwrap(), Rc::new(move |v: &mut V, _| v.log.push(tag)));
}

#[test]
fn modifier_binding_beats_focused_field() {
    let mut t = tree(true);
    let mut v = V::default();
    bind(&mut t, "cmd-k", "palette");
    assert!(press(&mut t, &mut v, "cmd-k"));
    assert_eq!(v.log, ["palette"], "o campo focado não engole o atalho");
}

#[test]
fn plain_binding_yields_to_handler_that_stops() {
    let mut t = tree(true);
    let mut v = V::default();
    bind(&mut t, "f5", "refresh");
    press(&mut t, &mut v, "f5");
    assert_eq!(v.log, ["field"]);
    let mut t = tree(false);
    let mut v = V::default();
    bind(&mut t, "f5", "refresh");
    assert!(press(&mut t, &mut v, "f5"));
    assert_eq!(v.log, ["field", "refresh"], "ninguém parou: o atalho roda depois");
}

#[test]
fn unbind_and_runtime_bind_via_cx() {
    let mut t = tree(false);
    let mut v = V::default();
    let mut cx = EventCx::default();
    cx.bind("cmd-b", |v: &mut V, _| v.log.push("b"));
    cx.bind("cmd-b", |v: &mut V, _| v.log.push("b2"));
    cx.bind("cmd-u", |_: &mut String, _| {});
    t.keymap.apply(std::mem::take(&mut cx.keymap_ops));
    assert_eq!(t.keymap.len(), 1, "rebind troca; view de outro tipo é ignorada");
    press(&mut t, &mut v, "cmd-b");
    assert_eq!(v.log, ["b2"]);
    cx.unbind("cmd-b");
    t.keymap.apply(std::mem::take(&mut cx.keymap_ops));
    assert!(t.keymap.is_empty());
    v.log.clear();
    press(&mut t, &mut v, "cmd-b");
    assert_eq!(v.log, ["field"]);
}

#[test]
fn claimed_keys_reach_the_focused_field_before_the_keymap() {
    for (stops, expect) in [(true, vec!["field"]), (false, vec!["field", "global"])] {
        let field = div().track_focus("field").w(50.0).h(20.0).claim_keys(|ev| ev.key == Key::Enter).on_key_down(move |v: &mut V, _, cx| {
            v.log.push("field");
            if stops {
                cx.stop_propagation();
            }
        });
        let mut t = Tree::new();
        t.rebuild(div().child(field), &TextStyle::default(), size(200.0, 200.0), &mut FakeMeasurer);
        bind(&mut t, "cmd-enter", "global");
        bind(&mut t, "cmd-k", "palette");
        let mut v = V::default();
        t.focus("field");
        press(&mut t, &mut v, "cmd-enter");
        assert_eq!(v.log, expect);
        v.log.clear();
        press(&mut t, &mut v, "cmd-k");
        assert_eq!(v.log, ["palette"], "só o que reivindicou");
        v.log.clear();
        t.blur();
        press(&mut t, &mut v, "cmd-enter");
        assert_eq!(v.log, ["global"], "sem foco o atalho é da janela");
    }
}

#[test]
fn outside_modals_binding_sleeps_while_a_modal_is_open() {
    use super::BindScope;
    let mut v = V::default();
    let mut t = tree(false);
    let mut cx = EventCx::default();
    cx.bind_in(BindScope::OutsideModals, "cmd-w", |v: &mut V, _| v.log.push("fecha aba"));
    cx.bind("cmd-q", |v: &mut V, _| v.log.push("sai"));
    t.keymap.apply(std::mem::take(&mut cx.keymap_ops));
    press(&mut t, &mut v, "cmd-w");
    assert_eq!(v.log, ["fecha aba"]);
    v.log.clear();
    let modal = overlay(Anchor::center(), div().track_focus("dlg").on_key_down(|v: &mut V, _, _| v.log.push("diálogo"))).modal();
    t.rebuild(div().child(modal), &TextStyle::default(), size(200.0, 200.0), &mut FakeMeasurer);
    press(&mut t, &mut v, "cmd-w");
    press(&mut t, &mut v, "cmd-q");
    assert_eq!(v.log, ["diálogo", "sai"]);
}
