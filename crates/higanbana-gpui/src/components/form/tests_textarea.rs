//! TextArea: Ctrl+Enter envia por padrão; com `submit_on_enter`, Enter envia e Shift+Enter quebra.
use super::test_util::{build, with_cx};
use super::{is_submit_key, TextArea};
use crate::anim::Animator;
use crate::components::basic::Component;
use crate::prelude::*;
use crate::Modifiers;

#[derive(Default)]
struct V {
    s: RichTextState,
    sent: Vec<String>,
}

fn area(v: &V, on_enter: bool) -> Element<V> {
    let mut a = Animator::default();
    with_cx(&mut a, |cx| {
        let t = TextArea::new("t", &v.s, |v: &mut V| &mut v.s).on_submit(|v, t, _| v.sent.push(t.to_owned()));
        div().child(if on_enter { t.submit_on_enter() } else { t }.render(cx))
    })
}

fn ev(shift: bool, ctrl: bool) -> KeyEvent {
    KeyEvent::new(Key::Enter, Modifiers { shift, ctrl, ..Modifiers::default() })
}

#[test]
fn tecla_de_envio_pura() {
    assert!(!is_submit_key(&ev(false, false), false), "padrão: Enter quebra a linha");
    assert!(is_submit_key(&ev(false, true), false));
    assert!(is_submit_key(&ev(false, false), true));
    assert!(!is_submit_key(&ev(true, false), true), "Shift+Enter quebra a linha");
    assert!(is_submit_key(&ev(false, true), true));
    assert!(!is_submit_key(&KeyEvent::new(Key::Tab, Modifiers::default()), true));
}

#[test]
fn enter_envia_e_shift_enter_quebra() {
    let mut v = V::default();
    let mut t = build(area(&v, true));
    t.focus("t");
    for c in "oi".chars() {
        t.char_input(c, &mut v, &mut EventCx::default());
    }
    t.key_down(&ev(true, false), &mut v, &mut EventCx::default());
    assert!(v.sent.is_empty(), "Shift+Enter não envia");
    assert_eq!(v.s.text().matches('\n').count(), 1, "{:?}", v.s.text());
    t.key_down(&ev(false, false), &mut v, &mut EventCx::default());
    assert_eq!(v.sent.len(), 1);
}

#[test]
fn sem_submit_on_enter_enter_so_quebra() {
    let mut v = V::default();
    let mut t = build(area(&v, false));
    t.focus("t");
    t.key_down(&ev(false, false), &mut v, &mut EventCx::default());
    assert!(v.sent.is_empty());
    t.key_down(&ev(false, true), &mut v, &mut EventCx::default());
    assert_eq!(v.sent.len(), 1);
}

#[test]
fn envio_vence_o_atalho_da_janela_com_a_mesma_combinacao() {
    let mut v = V { s: RichTextState::with_text("oi"), ..V::default() };
    let mut t = build(area(&v, false));
    t.keymap.bind(crate::Keystroke::parse("cmd-enter").unwrap(), std::rc::Rc::new(|v: &mut V, _| v.sent.push("global".into())));
    let send = KeyEvent::new(Key::Enter, Modifiers::platform_command());
    t.key_down(&send, &mut v, &mut EventCx::default());
    t.focus("t");
    t.key_down(&send, &mut v, &mut EventCx::default());
    assert_eq!(v.sent, ["global", "oi"]);
}
