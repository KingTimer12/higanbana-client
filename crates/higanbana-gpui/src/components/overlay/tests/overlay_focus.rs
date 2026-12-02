//! Foco dos overlays: autofocus ao aparecer, devolução ao fechar (inclusive aninhados).
use super::Harness;
use crate::prelude::*;
use crate::Tree;

#[derive(Default)]
struct V {
    /// Quantos modais aninhados estão abertos (0, 1 ou 2).
    depth: u8,
    plain: bool,
}

fn btn(id: &'static str) -> Element<V> {
    div().track_focus(id).w(20.0).h(20.0).into()
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    let (depth, plain) = (v.depth, v.plain);
    h.frame(t, |_| {
        let mut root = div().size_full().child(btn("fora"));
        if depth >= 1 {
            let inner = (depth >= 2).then(|| overlay(Anchor::center(), div().id("m2").child(btn("b2"))).modal().autofocus("b2"));
            let mut m1 = div().id("m1").child(btn("b1")).child(btn("b1x"));
            if let Some(i) = inner {
                m1 = m1.child(i);
            }
            root = root.child(overlay(Anchor::center(), m1).modal().autofocus("b1"));
        }
        if plain {
            root = root.child(overlay(Anchor::at(crate::point(10.0, 10.0)), div().child(btn("p"))).autofocus("p"));
        }
        root.into()
    });
}

#[test]
fn autofocus_on_appear_and_restore_on_close() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    t.focus("fora");
    v.depth = 1;
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("b1".into()));
    assert!(t.take_focus_moved());
    // Foco movido dentro do modal não é desfeito nas reconstruções seguintes.
    t.focus("b1x");
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("b1x".into()));
    assert!(!t.take_focus_moved());
    v.depth = 0;
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("fora".into()), "volta para quem tinha o foco");
}

#[test]
fn nested_modals_restore_in_order() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    t.focus("fora");
    v.depth = 1;
    frame(&mut h, &mut t, &v);
    t.focus("b1x");
    v.depth = 2;
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("b2".into()));
    v.depth = 1;
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("b1x".into()), "o interno devolve ao externo");
    v.depth = 0;
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("fora".into()));
}

#[test]
fn closing_both_at_once_restores_outermost() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    t.focus("fora");
    v.depth = 1;
    frame(&mut h, &mut t, &v);
    v.depth = 2;
    frame(&mut h, &mut t, &v);
    v.depth = 0;
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("fora".into()));
}

#[test]
fn restore_keeps_focus_moved_outside() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    v.depth = 1;
    frame(&mut h, &mut t, &v);
    // O app mudou o foco para um elemento que continua na árvore: não é desfeito.
    t.focus("fora");
    v.depth = 0;
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("fora".into()));
}

#[test]
fn non_modal_autofocus_does_not_restore() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    t.focus("fora");
    v.plain = true;
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("p".into()));
    v.plain = false;
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("p".into()), "sem modal, o foco não volta");
}
