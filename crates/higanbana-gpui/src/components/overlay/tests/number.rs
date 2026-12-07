//! NumberInput: setas com Shift, botões, roda só com foco e texto inválido revertendo no blur.
use super::{center, click, key, Harness};
use crate::components::{Component, NumberInput, NumberState};
use crate::prelude::*;
use crate::{Modifiers, Tree};

#[derive(Default)]
struct V {
    n: NumberState,
    log: Vec<f64>,
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    h.frame(t, |cx| {
        let n = NumberInput::new("qtd", &v.n, |v: &mut V| &mut v.n).range(0.0, 50.0).on_change(|v: &mut V, x, _| v.log.push(x)).width(160.0).render(cx);
        div().size_full().p(10.0).child(n).child(div().id("outro").track_focus("outro").w(20.0).h(20.0))
    });
}

#[test]
fn arrows_step_and_shift_multiplies() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V { n: NumberState::new(5.0), ..V::default() });
    frame(&mut h, &mut t, &v);
    t.focus("qtd");
    let mut cx = EventCx::default();
    t.key_down(&key(Key::Up), &mut v, &mut cx);
    assert_eq!(v.n.value(), 6.0);
    t.key_down(&KeyEvent::new(Key::Up, Modifiers { shift: true, ..Modifiers::default() }), &mut v, &mut cx);
    assert_eq!(v.n.value(), 16.0);
    t.key_down(&KeyEvent::new(Key::Down, Modifiers { shift: true, ..Modifiers::default() }), &mut v, &mut cx);
    t.key_down(&KeyEvent::new(Key::Down, Modifiers { shift: true, ..Modifiers::default() }), &mut v, &mut cx);
    assert_eq!(v.n.value(), 0.0, "para no mínimo");
    assert_eq!(v.n.text(), "0");
    assert_eq!(v.log, [6.0, 16.0, 6.0, 0.0]);
}

#[test]
fn plus_minus_buttons_step() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V { n: NumberState::new(49.0), ..V::default() });
    frame(&mut h, &mut t, &v);
    let plus = center(&t, NumberInput::<V>::button_id("qtd", 1));
    click(&mut t, &mut v, plus);
    assert_eq!(v.n.value(), 50.0);
    frame(&mut h, &mut t, &v);
    click(&mut t, &mut v, plus);
    assert_eq!(v.n.value(), 50.0, "+ desabilitado no máximo");
    let minus = center(&t, NumberInput::<V>::button_id("qtd", -1));
    click(&mut t, &mut v, minus);
    assert_eq!(v.n.value(), 49.0);
}

#[test]
fn wheel_only_when_focused() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V { n: NumberState::new(10.0), ..V::default() });
    frame(&mut h, &mut t, &v);
    let p = center(&t, "qtd");
    t.mouse_move(p);
    let mut cx = EventCx::default();
    t.wheel(0.0, 1.0, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.n.value(), 10.0, "sem foco a roda não mexe");
    t.focus("qtd");
    frame(&mut h, &mut t, &v);
    t.mouse_move(p);
    let mut cx = EventCx::default();
    assert!(t.wheel(0.0, 1.0, Modifiers::default(), &mut v, &mut cx));
    assert_eq!(v.n.value(), 11.0);
    t.wheel(0.0, -2.0, Modifiers::default(), &mut v, &mut EventCx::default());
    assert_eq!(v.n.value(), 10.0);
}

#[test]
fn typing_commits_valid_and_invalid_reverts_on_blur() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V { n: NumberState::new(3.0), ..V::default() });
    frame(&mut h, &mut t, &v);
    t.focus("qtd");
    frame(&mut h, &mut t, &v);
    let mut cx = EventCx::default();
    t.char_input('7', &mut v, &mut cx);
    assert_eq!(v.n.value(), 37.0);
    t.char_input('x', &mut v, &mut cx);
    assert_eq!((v.n.text().as_str(), v.n.value()), ("37x", 37.0), "inválido não muda o valor");
    frame(&mut h, &mut t, &v);
    assert_eq!(v.n.text(), "37x", "com foco o texto fica como está");
    t.focus("outro");
    frame(&mut h, &mut t, &v);
    assert_eq!(v.n.text(), "37", "sem foco volta ao valor válido");
    t.focus("qtd");
    frame(&mut h, &mut t, &v);
    t.char_input('9', &mut v, &mut cx);
    assert_eq!(v.n.value(), 50.0, "fora da faixa vira o máximo");
    t.focus("outro");
    frame(&mut h, &mut t, &v);
    assert_eq!(v.n.text(), "50");
}
