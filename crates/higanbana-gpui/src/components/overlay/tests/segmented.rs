//! SegmentedControl: clique e teclado trocam; o indicador desliza com mola e assenta.
use super::{center, click, key, Harness};
use crate::components::{Component, SegmentedControl};
use crate::prelude::*;
use crate::Tree;

#[derive(Default)]
struct V {
    sel: usize,
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    h.frame(t, |cx| {
        let s = SegmentedControl::new("vista", v.sel)
            .items(["Lista", "Grade", "Colunas"])
            .on_change(|v: &mut V, i, _| v.sel = i)
            .render(cx);
        div().size_full().p(10.0).child(s)
    });
}

fn indicator_x(t: &Tree<V>) -> f32 {
    t.rect(t.find(SegmentedControl::<V>::indicator_id("vista")).expect("indicador")).origin.x
}

fn option_x(t: &Tree<V>, i: usize) -> f32 {
    t.rect(t.find(SegmentedControl::<V>::option_id("vista", i)).unwrap()).origin.x
}

#[test]
fn indicator_springs_to_new_option_and_settles() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    assert!(t.find(SegmentedControl::<V>::indicator_id("vista")).is_none(), "primeiro frame mede");
    frame(&mut h, &mut t, &v);
    assert_eq!(indicator_x(&t), option_x(&t, 0));
    let p = center(&t, SegmentedControl::<V>::option_id("vista", 2));
    click(&mut t, &mut v, p);
    assert_eq!(v.sel, 2);
    frame(&mut h, &mut t, &v);
    h.advance(40);
    frame(&mut h, &mut t, &v);
    let mid = indicator_x(&t);
    assert!(mid > option_x(&t, 0) && mid < option_x(&t, 2), "no meio do caminho: {mid}");
    for _ in 0..60 {
        h.advance(16);
        frame(&mut h, &mut t, &v);
    }
    assert!((indicator_x(&t) - option_x(&t, 2)).abs() < 0.5);
    assert!(h.wake.is_none(), "em repouso não pede frame");
}

#[test]
fn arrow_keys_change_selection() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    t.focus("vista");
    let mut cx = EventCx::default();
    t.key_down(&key(Key::Right), &mut v, &mut cx);
    assert_eq!(v.sel, 1);
    frame(&mut h, &mut t, &v);
    t.key_down(&key(Key::End), &mut v, &mut cx);
    assert_eq!(v.sel, 2);
}

#[test]
fn by_value_reports_the_value_and_accepts_an_unknown_current() {
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Ssl {
        Off,
        Require,
        Verify,
    }
    let mut v = Ssl::Verify;
    let (mut h, mut t) = (Harness::new(), Tree::new());
    h.frame(&mut t, |cx| {
        SegmentedControl::by_value("ssl", &v, [(Ssl::Off, "Não"), (Ssl::Require, "Exigir")], |v: &mut Ssl, s, _| *v = s).render(cx)
    });
    assert!(h.wake.is_none(), "sem opção marcada não há indicador a medir");
    let p = center(&t, SegmentedControl::<Ssl>::option_id("ssl", 1));
    click(&mut t, &mut v, p);
    assert_eq!(v, Ssl::Require);
}
