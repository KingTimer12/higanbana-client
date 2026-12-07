//! ConfirmDialog: confirmar/cancelar, botão destrutivo e "Não perguntar de novo".
use super::{center, click, key, Harness};
use crate::components::{Component, ConfirmDialog};
use crate::prelude::*;
use crate::Tree;

#[derive(Default)]
struct V {
    open: bool,
    dont: Option<bool>,
    confirmed: Option<Option<bool>>,
    cancelled: u32,
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    let (open, dont) = (v.open, v.dont);
    h.frame(t, |cx| {
        let d = ConfirmDialog::new("apagar", open)
            .title("Apagar arquivo?")
            .text("Esta ação não pode ser desfeita.")
            .labels("Apagar", "Cancelar")
            .dont_ask_again(dont)
            .on_dont_ask_again(|v: &mut V, b, _| v.dont = Some(b))
            .on_confirm(|v: &mut V, d, _| {
                v.confirmed = Some(d);
                v.open = false;
            })
            .on_cancel(|v: &mut V, _, _| {
                v.cancelled += 1;
                v.open = false;
            })
            .render(cx);
        div().size_full().child(d)
    });
}

fn opened(dont: Option<bool>) -> (Harness, Tree<V>, V) {
    let (mut h, mut t, v) = (Harness::new(), Tree::new(), V { open: true, dont, ..V::default() });
    for _ in 0..3 {
        frame(&mut h, &mut t, &v);
        h.advance(300);
    }
    (h, t, v)
}

#[test]
fn confirmar_relata_a_caixa_marcada() {
    let (mut h, mut t, mut v) = opened(Some(false));
    let p = center(&t, ConfirmDialog::<V>::dont_ask_id("apagar"));
    click(&mut t, &mut v, p);
    assert_eq!(v.dont, Some(true));
    frame(&mut h, &mut t, &v);
    let p = center(&t, ConfirmDialog::<V>::confirm_id("apagar"));
    click(&mut t, &mut v, p);
    assert_eq!(v.confirmed, Some(Some(true)));
    assert!(!v.open);
}

#[test]
fn sem_caixa_relata_none_e_cancelar_fecha() {
    let (_h, mut t, mut v) = opened(None);
    assert!(t.find(ConfirmDialog::<V>::dont_ask_id("apagar")).is_none());
    let p = center(&t, ConfirmDialog::<V>::confirm_id("apagar"));
    click(&mut t, &mut v, p);
    assert_eq!(v.confirmed, Some(None));
    let (_h, mut t, mut v) = opened(None);
    let p = center(&t, ConfirmDialog::<V>::cancel_id("apagar"));
    click(&mut t, &mut v, p);
    assert_eq!((v.cancelled, v.open, v.confirmed), (1, false, None));
}

#[test]
fn escape_cancela() {
    let (_h, mut t, mut v) = opened(Some(true));
    let mut cx = EventCx::default();
    assert!(t.key_down(&key(Key::Escape), &mut v, &mut cx));
    assert_eq!((v.cancelled, v.open), (1, false));
}
