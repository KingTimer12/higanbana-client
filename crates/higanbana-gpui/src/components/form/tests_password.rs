//! PasswordInput e buffer secreto: capacidade fixa, sem desfazer, revelar/remascarar,
//! senha salva, força, Caps Lock e tremida.
use super::test_util::{build, paint, with_cx};
use super::{shake_offset, PasswordInput, PasswordState, Strength, SAVED_PLACEHOLDER, SHAKE_DURATION};
use crate::anim::Animator;
use crate::components::basic::Component;
use crate::components::overlay::common::sub;
use crate::prelude::*;
use crate::text_input::{Clipboard, InputOutcome, SECRET_CAPACITY};
use crate::element::ElementId;
use crate::{Modifiers, MouseButton, Tree};
use std::time::Duration;

#[derive(Default)]
struct V {
    p: PasswordState,
    forgot: u32,
    saved: bool,
}

fn view(v: &V, a: &mut Animator) -> Element<V> {
    with_cx(a, |cx| {
        let p = PasswordInput::new("pw", &v.p, |v: &mut V| &mut v.p)
            .width(240.0)
            .saved(v.saved)
            .strength(Strength::estimate)
            .on_forget(|v, _| {
                v.forgot += 1;
                v.saved = false;
            });
        div().child(p.render(cx))
    })
}

fn click(t: &mut Tree<V>, v: &mut V, id: impl Into<ElementId>) {
    let i = t.find(id).expect("elemento");
    let r = t.rect(i);
    let c = crate::point(r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height / 2.0);
    let mut cx = EventCx::default();
    t.mouse_down(c, MouseButton::Left, Modifiers::default(), v, &mut cx);
    t.mouse_up(c, MouseButton::Left, Modifiers::default(), v, &mut cx);
}

struct Mem(Option<String>);
impl Clipboard for Mem {
    fn set_text(&mut self, t: &str) {
        self.0 = Some(t.into());
    }
    fn get_text(&mut self) -> Option<String> {
        self.0.clone()
    }
}

#[test]
fn secret_buffer_reserves_and_does_not_reallocate_while_typing() {
    let mut s = TextInputState::secret();
    assert!(s.is_secret());
    assert!(s.text.capacity() >= SECRET_CAPACITY);
    let ptr = s.text.as_ptr();
    for _ in 0..200 {
        s.handle_char('a');
    }
    assert_eq!(s.text.as_ptr(), ptr, "sem realocação dentro da capacidade reservada");
    // Passar da capacidade: buffer novo (copiado), conteúdo preservado.
    s.insert(&"b".repeat(SECRET_CAPACITY));
    assert_eq!(s.text().len(), 200 + SECRET_CAPACITY);
    assert!(s.text().starts_with("aaa") && s.text().ends_with("bbb"));
    let cap = s.text.capacity();
    s.clear();
    assert!(s.is_empty() && s.caret() == 0);
    assert_eq!(s.text.capacity(), cap, "clear zera sem soltar o buffer");
    s.set_text("nova");
    assert_eq!(s.text(), "nova");
}

#[test]
fn secret_debug_redacts_text() {
    let s = TextInputState::with_text("visivel");
    assert!(format!("{s:?}").contains("visivel"));
    let mut s = TextInputState::secret();
    s.set_text("hunter2");
    assert!(!format!("{s:?}").contains("hunter2"));
}

#[test]
fn text_input_has_no_undo() {
    // Sem histórico de desfazer: Cmd/Ctrl+Z e Cmd/Ctrl+Y não mexem no texto.
    let mut s = TextInputState::secret();
    s.set_text("abc");
    s.backspace(false);
    for c in ['z', 'y'] {
        let ev = KeyEvent::new(Key::Char(c), Modifiers::platform_command());
        assert_eq!(s.handle_key(&ev, &mut Mem(None)), InputOutcome::Ignored);
        let ev = KeyEvent::new(Key::Char(c), Modifiers { shift: true, ..Modifiers::platform_command() });
        assert_eq!(s.handle_key(&ev, &mut Mem(None)), InputOutcome::Ignored);
    }
    assert_eq!(s.text(), "ab");
}

#[test]
fn masked_by_default_reveal_toggles_and_remasks_on_blur() {
    let mut v = V::default();
    v.p.input.set_text("segredo");
    let mut a = Animator::default();
    let mut t = build(view(&v, &mut a));
    let r = paint(&t);
    assert!(r.texts.iter().any(|s| s == "•••••••"), "{:?}", r.texts);
    assert!(!r.texts.iter().any(|s| s.contains("segredo")));
    t.focus("pw");
    assert!(t.focused_secret_field(), "campo de senha focado liga o modo secreto");
    click(&mut t, &mut v, sub("pw".into(), "olho"));
    assert!(v.p.is_revealed());
    // Com foco no campo continua revelado, em claro, e ainda é campo secreto (IME desligado).
    let mut t = build(focused_view(&v, &mut a));
    assert!(v.p.is_revealed());
    assert!(paint(&t).texts.iter().any(|s| s == "segredo"));
    t.focus("pw");
    assert!(t.focused_secret_field());
    // Sem foco, o próximo render remascara.
    let _ = build(view(&v, &mut a));
    assert!(!v.p.is_revealed());
}

fn focused_view(v: &V, a: &mut Animator) -> Element<V> {
    let theme = Theme::dark();
    let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], crate::Stats::default(), a)
        .with_focus(crate::cx::FocusInfo { focused: Some("pw".into()), visible: false });
    PasswordInput::new("pw", &v.p, |v: &mut V| &mut v.p).width(240.0).render(&mut cx)
}

#[test]
fn remask_can_be_disabled() {
    let mut v = V::default();
    v.p.set_revealed(true);
    let mut a = Animator::default();
    let _ = build(with_cx(&mut a, |cx| PasswordInput::new("pw", &v.p, |v: &mut V| &mut v.p).remask_on_blur(false).render(cx)));
    assert!(v.p.is_revealed());
    v.p.toggle_revealed();
    assert!(!v.p.is_revealed());
}

#[test]
fn copy_blocked_only_while_masked() {
    let mut v = V::default();
    v.p.input.set_text("abc");
    v.p.input.select_all();
    let mut a = Animator::default();
    let mut t = build(view(&v, &mut a));
    t.focus("pw");
    let copy = KeyEvent::new(Key::Char('c'), Modifiers::platform_command());
    let mut cx = EventCx::default();
    t.key_down(&copy, &mut v, &mut cx);
    let cut = KeyEvent::new(Key::Char('x'), Modifiers::platform_command());
    t.key_down(&cut, &mut v, &mut cx);
    assert_eq!(v.p.text(), "abc", "recortar bloqueado com máscara");
}

#[test]
fn saved_shows_placeholder_and_forget() {
    let mut v = V { saved: true, ..V::default() };
    let mut a = Animator::default();
    let mut t = build(view(&v, &mut a));
    assert!(paint(&t).texts.iter().any(|s| s == SAVED_PLACEHOLDER));
    click(&mut t, &mut v, sub("pw".into(), "esquecer"));
    assert_eq!(v.forgot, 1);
    // Digitar substitui: com texto, nem placeholder nem Esquecer.
    v.saved = true;
    v.p.input.set_text("x");
    let t = build(view(&v, &mut a));
    assert!(t.find(sub("pw".into(), "esquecer")).is_none());
    assert!(!paint(&t).texts.iter().any(|s| s == SAVED_PLACEHOLDER));
}

#[test]
fn strength_estimate_and_bar_segments() {
    assert_eq!(Strength::estimate(""), Strength::Empty);
    assert_eq!(Strength::estimate("abc"), Strength::Weak);
    assert!(Strength::estimate("abcdefgh1") >= Strength::Fair);
    assert_eq!(Strength::estimate("Correto-Cavalo-9-Bateria"), Strength::Strong);
    assert_eq!(Strength::Strong.level(), 4);
    let mut v = V::default();
    v.p.input.set_text("Correto-Cavalo-9-Bateria");
    let mut a = Animator::default();
    let t = build(view(&v, &mut a));
    let theme = Theme::dark();
    let lit = paint(&t).quads.iter().filter(|(r, c)| r.size.height == 4.0 && *c == theme.success).count();
    assert_eq!(lit, 4, "quatro segmentos na cor de forte");
}

#[test]
fn caps_lock_from_key_events() {
    let mut v = V::default();
    let mut a = Animator::default();
    let mut t = build(view(&v, &mut a));
    t.focus("pw");
    let ev = KeyEvent::new(Key::Char('a'), Modifiers { caps_lock: true, ..Modifiers::default() });
    let mut cx = EventCx::default();
    t.key_down(&ev, &mut v, &mut cx);
    assert!(v.p.caps_lock());
    assert!(cx.is_notified());
    let ev = KeyEvent::new(Key::Char('a'), Modifiers::default());
    t.key_down(&ev, &mut v, &mut EventCx::default());
    assert!(!v.p.caps_lock());
}

#[test]
fn shake_is_a_damped_spring_that_settles() {
    assert_eq!(shake_offset(Duration::ZERO), 0.0);
    assert_eq!(shake_offset(SHAKE_DURATION), 0.0);
    let peak = (1..20).map(|ms| shake_offset(Duration::from_millis(ms)).abs()).fold(0.0, f32::max);
    let late = (400..500).map(|ms| shake_offset(Duration::from_millis(ms)).abs()).fold(0.0, f32::max);
    assert!(peak > 3.0 && late < peak / 10.0, "peak {peak}, late {late}");
    let mut v = V::default();
    let mut cx = EventCx::default();
    v.p.shake(&mut cx);
    assert!(cx.is_notified());
    let (_, active) = v.p.shake_now(std::time::Instant::now());
    assert!(active);
    let (dx, active) = v.p.shake_now(std::time::Instant::now() + SHAKE_DURATION);
    assert!(!active && dx == 0.0, "em repouso não anda nem pede frames");
    let mut p = PasswordState::new();
    p.start_shake();
    assert!(p.shake_now(std::time::Instant::now()).1, "sem EventCx também começa");
}
