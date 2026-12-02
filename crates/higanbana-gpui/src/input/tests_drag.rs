//! Arrastar e soltar entre elementos — sem GPU.
use crate::layout::FakeMeasurer;
use crate::prelude::*;
use crate::{point, size, ElementId, Modifiers, MouseButton, TextStyle, Tree};

#[derive(Default)]
struct V {
    clicks: u32,
    drops: Vec<(String, u32, f32)>,
    ends: Vec<bool>,
}

fn build(root: Element<V>) -> Tree<V> {
    let mut t = Tree::new();
    t.rebuild(root, &TextStyle::default(), size(300.0, 300.0), &mut FakeMeasurer);
    t
}

/// Fonte "src" em (0,0)-(50,50) com payload `u32` 7; alvo "a" (aceita u32) em y 100..200,
/// com alvo interno "in" (aceita u32) e "str" (só String) em y 200..250.
fn scene() -> Element<V> {
    div()
        .flex_col()
        .child(
            div().id("src").w(50.0).h(50.0).draggable(|_: &V| 7u32).on_click(|v: &mut V, _, _| v.clicks += 1).on_drag_end(|v: &mut V, c, _| v.ends.push(c)),
        )
        .child(div().h(50.0).flex_shrink_0())
        .child(
            div()
                .id("a")
                .w(100.0)
                .h(100.0)
                .flex_shrink_0()
                .on_drop(|v: &mut V, n: &u32, ev, _| v.drops.push(("a".into(), *n, ev.fraction().y)))
                .child(div().absolute().top(0.0).left(60.0).w(40.0).h(40.0).id("in").on_drop(|v: &mut V, n: &u32, _, _| v.drops.push(("in".into(), *n, 0.0)))),
        )
        .child(div().id("str").w(100.0).h(50.0).flex_shrink_0().on_drop(|v: &mut V, _: &String, _, _| v.drops.push(("str".into(), 0, 0.0))))
}

fn mods() -> Modifiers {
    Modifiers::default()
}

fn drag(t: &mut Tree<V>, v: &mut V, path: &[(f32, f32)]) -> EventCx {
    let mut cx = EventCx::default();
    let (x, y) = path[0];
    t.mouse_down(point(x, y), MouseButton::Left, mods(), v, &mut cx);
    for &(x, y) in &path[1..] {
        t.pointer_move(point(x, y), mods(), v, &mut cx);
    }
    cx
}

fn release(t: &mut Tree<V>, v: &mut V, x: f32, y: f32) {
    t.mouse_up(point(x, y), MouseButton::Left, mods(), v, &mut EventCx::default());
}

#[test]
fn under_threshold_is_a_click() {
    let mut t = build(scene());
    let mut v = V::default();
    drag(&mut t, &mut v, &[(10.0, 10.0), (12.0, 12.0)]);
    assert!(!t.is_dragging());
    assert!(t.drag_info().is_none());
    release(&mut t, &mut v, 12.0, 12.0);
    assert_eq!(v.clicks, 1);
    assert!(v.ends.is_empty());
}

#[test]
fn drop_on_target_with_fraction_and_no_click() {
    let mut t = build(scene());
    let mut v = V::default();
    let cx = drag(&mut t, &mut v, &[(10.0, 10.0), (10.0, 20.0), (20.0, 175.0)]);
    assert!(cx.is_notified(), "arraste pede reconstrução");
    let info = t.drag_info().expect("arraste ativo");
    assert_eq!(info.source, Some(ElementId::from("src")));
    assert_eq!(info.over, Some(ElementId::from("a")));
    assert_eq!(info.payload::<u32>(), Some(&7));
    assert!((info.fraction().unwrap().y - 0.75).abs() < 1e-4);
    release(&mut t, &mut v, 20.0, 175.0);
    assert_eq!(v.drops, vec![("a".to_string(), 7, 0.75)]);
    assert_eq!(v.ends, vec![false]);
    assert_eq!(v.clicks, 0, "arraste não clica");
    assert!(!t.is_dragging());
}

#[test]
fn innermost_accepting_target_wins() {
    let mut t = build(scene());
    let mut v = V::default();
    drag(&mut t, &mut v, &[(10.0, 10.0), (80.0, 110.0)]);
    assert_eq!(t.drag_info().unwrap().over, Some(ElementId::from("in")));
    release(&mut t, &mut v, 80.0, 110.0);
    assert_eq!(v.drops[0].0, "in");
}

#[test]
fn accept_filter_rejects_and_drop_cancels() {
    let mut t = build(scene());
    let mut v = V::default();
    drag(&mut t, &mut v, &[(10.0, 10.0), (20.0, 220.0)]);
    assert_eq!(t.drag_info().unwrap().over, None, "\"str\" só aceita String");
    release(&mut t, &mut v, 20.0, 220.0);
    assert!(v.drops.is_empty());
    assert_eq!(v.ends, vec![true]);
}

#[test]
fn drop_outside_cancels() {
    let mut t = build(scene());
    let mut v = V::default();
    drag(&mut t, &mut v, &[(10.0, 10.0), (250.0, 280.0)]);
    assert!(t.is_dragging());
    release(&mut t, &mut v, 250.0, 280.0);
    assert!(v.drops.is_empty());
    assert_eq!(v.ends, vec![true]);
}

#[test]
fn escape_cancels() {
    let mut t = build(scene());
    let mut v = V::default();
    drag(&mut t, &mut v, &[(10.0, 10.0), (20.0, 150.0)]);
    let mut cx = EventCx::default();
    assert!(t.key_down(&KeyEvent::new(Key::Escape, mods()), &mut v, &mut cx));
    assert!(cx.is_notified());
    assert!(!t.is_dragging());
    assert_eq!(v.ends, vec![true]);
    release(&mut t, &mut v, 20.0, 150.0);
    assert!(v.drops.is_empty(), "soltar depois do Esc não solta");
    assert_eq!(v.clicks, 0);
}

#[test]
fn no_session_without_draggable() {
    let mut t = build(div().child(div().w(50.0).h(50.0).on_click(|v: &mut V, _, _| v.clicks += 1)));
    let mut v = V::default();
    let cx = drag(&mut t, &mut v, &[(10.0, 10.0), (40.0, 40.0)]);
    assert!(t.drag.is_none());
    assert!(!cx.is_notified());
    release(&mut t, &mut v, 40.0, 40.0);
    assert_eq!(v.clicks, 1);
}
