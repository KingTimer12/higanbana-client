//! Toasts: ordem, limite visível, vencimento (com redesenho agendado) e "×".
use super::{center, click, Harness};
use crate::components::{Toast, Toaster, Toasts};
use crate::components::Component;
use crate::prelude::*;
use crate::Tree;
use std::time::Duration;

#[derive(Default)]
struct V {
    toasts: Toasts,
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    h.frame(t, |cx| div().size_full().child(Toaster::new("toaster", &v.toasts, |v: &mut V| &mut v.toasts).render(cx)));
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn newest_first_capped_and_expire_in_order() {
    let h = Harness::new();
    let mut q = Toasts::new().max_visible(2);
    let a = q.push_at(Toast::new("a").duration(ms(1000)), h.t0);
    let b = q.push_at(Toast::new("b").duration(ms(1000)), h.t0 + ms(100));
    let c = q.push_at(Toast::new("c").duration(ms(1000)), h.t0 + ms(200));
    assert_eq!(q.visible_ids(h.t0 + ms(200)), vec![c, b], "máximo 2, mais novo primeiro");
    assert_eq!(q.visible_ids(h.t0 + ms(1050)), vec![c, b], "a venceu primeiro");
    assert_eq!(q.visible_ids(h.t0 + ms(1150)), vec![c]);
    q.push_at(Toast::new("d"), h.t0 + ms(1150));
    assert_eq!(q.len(), 2, "vencidos saem da memória no push");
    let _ = a;
}

#[test]
fn toaster_schedules_wake_and_hides_expired() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    v.toasts.push_at(Toast::new("Salvo").description("ok").duration(ms(1000)), h.t0);
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 1);
    assert_eq!(h.wake, Some(h.t0 + ms(850)), "acorda no início do fade de saída");
    h.advance(1001);
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 0);
}

#[test]
fn close_button_dismisses() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    let id = v.toasts.push_at(Toast::new("x"), h.t0);
    frame(&mut h, &mut t, &v);
    let close = super::super::common::sub(super::super::common::sub_i("toaster".into(), "toast", id.0 as usize), "fechar");
    let p = center(&t, close);
    click(&mut t, &mut v, p);
    assert!(v.toasts.is_empty());
}

fn card_key(id: crate::components::ToastId) -> crate::ElementId {
    super::super::common::sub_i("toaster".into(), "toast", id.0 as usize)
}

fn mv<V>(t: &mut Tree<V>, v: &mut V, p: crate::Point) {
    t.pointer_move(p, crate::Modifiers::default(), v, &mut crate::cx::EventCx::default());
}

#[test]
fn hover_pauses_expiry_and_leave_resumes() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    let id = v.toasts.push_at(Toast::new("x").duration(ms(1000)), h.t0);
    frame(&mut h, &mut t, &v);
    let p = center(&t, card_key(id));
    mv(&mut t, &mut v, p);
    h.advance(2000);
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 1, "congelado no hover, mesmo vencido");
    assert_eq!(h.wake, None, "sem vencimento agendado enquanto pausado");
    mv(&mut t, &mut v, crate::point(5.0, 5.0));
    // Os handlers usam o relógio real; volta o relógio falso para perto dele.
    h.now = h.t0 + ms(20);
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 1, "retomou com o prazo restante");
    assert!(h.wake.is_some());
    h.advance(1500);
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 0);
}

#[test]
fn drag_past_threshold_dismisses() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    let id = v.toasts.push_at(Toast::new("x").duration(ms(4000)), h.t0);
    frame(&mut h, &mut t, &v);
    let p = center(&t, card_key(id));
    let mut cx = crate::cx::EventCx::default();
    let m = crate::Modifiers::default();
    t.mouse_down(p, crate::MouseButton::Left, m, &mut v, &mut cx);
    t.pointer_move(crate::point(p.x + 150.0, p.y), m, &mut v, &mut cx);
    assert_eq!(v.toasts.drag_offset(id), Some(150.0));
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 1, "arrastando: ainda visível");
    t.mouse_up(crate::point(p.x + 150.0, p.y), crate::MouseButton::Left, m, &mut v, &mut cx);
    assert_eq!(v.toasts.drag_offset(id), None);
    h.advance(250);
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 0, "dispensado sai em instantes, sem esperar os 4 s");
}

#[test]
fn short_drag_springs_back_and_keeps_toast() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    let id = v.toasts.push_at(Toast::new("x").duration(ms(4000)), h.t0);
    frame(&mut h, &mut t, &v);
    let p = center(&t, card_key(id));
    let mut cx = crate::cx::EventCx::default();
    let m = crate::Modifiers::default();
    t.mouse_down(p, crate::MouseButton::Left, m, &mut v, &mut cx);
    t.pointer_move(crate::point(p.x + 30.0, p.y), m, &mut v, &mut cx);
    t.mouse_up(crate::point(p.x + 30.0, p.y), crate::MouseButton::Left, m, &mut v, &mut cx);
    h.advance(100);
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 1);
    assert_eq!(v.toasts.visible_ids(h.now), vec![id]);
}

/// Aviso de erro: cartão no fundo do tema com ícone e borda na cor do tom, não um bloco cheio.
#[test]
fn destrutivo_e_tom_de_erro_tem_a_mesma_cara() {
    use crate::components::{ToastTone, Variant};
    let th = Theme::dark();
    let look = |toast: Toast| {
        let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
        let id = v.toasts.push_at(toast, h.t0);
        frame(&mut h, &mut t, &v);
        let style = &t.nodes[t.find(card_key(id)).unwrap()].style;
        let icon = t.nodes.iter().find_map(|n| match &n.kind {
            crate::tree::node::NodeKind::Icon(name, _) => Some((*name, n.text.color)),
            _ => None,
        });
        (style.background, style.border_color, icon)
    };
    let error = look(Toast::new("x").tone(ToastTone::Error));
    let (name, red) = ToastTone::Error.look(&th);
    assert_eq!(error.0, Some(th.background));
    assert_eq!(error.2, Some((name, red)));
    assert_ne!(error.1, th.border);
    assert_eq!(look(Toast::new("x").variant(Variant::Destructive)), error);
    let (name, color) = ToastTone::Success.look(&th);
    assert_eq!(look(Toast::new("x").tone(ToastTone::Success)).2, Some((name, color)));
    assert_eq!(look(Toast::new("x")).2, None, "sem tom, sem ícone");
}
