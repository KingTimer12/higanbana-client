//! IconButton sem GPU: cores do toggle, tamanhos, clique e toggle.
use super::tests::{render, V};
use super::*;
use crate::components::{ComponentSize, Variant};
use crate::layout::tests::build;
use crate::prelude::*;
use crate::{point, Modifiers, MouseButton};

#[test]
fn pressionado_usa_accent_em_repouso() {
    let t = Theme::dark();
    let off = icon_button_colors(&t, Variant::Ghost, false);
    let on = icon_button_colors(&t, Variant::Ghost, true);
    assert_eq!(off.bg, Color::TRANSPARENT);
    assert_eq!(on.bg, t.accent);
    assert_eq!(on.fg, t.accent_foreground);
    assert_eq!(on.border, off.border);
}

#[test]
fn quadrado_segue_a_altura_do_tamanho() {
    assert_eq!(icon_button_metrics(ComponentSize::Regular), (32.0, 16.0));
    assert_eq!(icon_button_metrics(ComponentSize::Compact), (24.0, 14.0));
}

fn click(e: Element<V>) -> V {
    let mut t = build(div().child(e), 200.0, 100.0);
    let (mut v, mut cx) = (V::default(), EventCx::default());
    let m = Modifiers::default();
    t.mouse_down(point(5.0, 5.0), MouseButton::Left, m, &mut v, &mut cx);
    t.mouse_up(point(5.0, 5.0), MouseButton::Left, m, &mut v, &mut cx);
    v
}

#[test]
fn clique_no_toggle_inverte() {
    let on = |p: bool| {
        render(IconButton::new("b", "bold").toggle(p).on_toggle(|v: &mut V, now, _| v.clicks = if now { 1 } else { 2 }))
    };
    assert_eq!(click(on(false)).clicks, 1);
    assert_eq!(click(on(true)).clicks, 2);
}

#[test]
fn clique_simples_e_desabilitado() {
    let b = |d: bool| render(IconButton::new("b", "x").disabled(d).on_click(|v: &mut V, _, _| v.clicks += 1));
    assert_eq!(click(b(false)).clicks, 1);
    assert_eq!(click(b(true)).clicks, 0);
}
