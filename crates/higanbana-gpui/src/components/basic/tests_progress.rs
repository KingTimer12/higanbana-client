//! Progress (trilho + preenchimento) e Spinner (ícone girando só enquanto renderizado).
use super::tests::{with_cx, V};
use super::{indeterminate_span, Progress, ProgressSize, Spinner, INDETERMINATE_WIDTH};
use crate::anim::Animator;
use crate::components::Component;
use crate::cx::FocusInfo;
use crate::layout::tests::build;
use crate::layout::FakeMeasurer;
use std::time::{Duration, Instant};
use crate::prelude::*;
use crate::style::Styled;

fn bar(value: f32) -> crate::Tree<V> {
    let e = with_cx(&mut Animator::default(), FocusInfo::default(), |cx| Progress::new("p").value(value).render(cx));
    build(div().w(200.0).child(e), 300.0, 100.0)
}

fn fill_width(t: &crate::Tree<V>) -> f32 {
    t.rect(t.find(Progress::<V>::fill_id("p")).unwrap()).size.width
}

#[test]
fn progress_fill_width() {
    let t = bar(25.0);
    assert_eq!(t.rect(1).size.width, 200.0);
    assert_eq!(fill_width(&t), 50.0);
}

#[test]
fn progress_clamps() {
    assert_eq!(fill_width(&bar(-5.0)), 0.0);
    assert_eq!(fill_width(&bar(150.0)), 200.0);
}

#[test]
fn progress_sizes_match_kit() {
    for (s, h) in [(ProgressSize::XSmall, 4.0), (ProgressSize::Small, 6.0), (ProgressSize::Medium, 8.0), (ProgressSize::Large, 10.0)] {
        let e = with_cx(&mut Animator::default(), FocusInfo::default(), |cx| Progress::new("p").size(s).render(cx));
        let t = build(div().w(100.0).child(e), 300.0, 100.0);
        assert_eq!(t.rect(1).size.height, h);
    }
}

#[test]
fn spinner_requests_frames_only_when_rendered() {
    let mut anim = Animator::default();
    anim.begin();
    let e = with_cx(&mut anim, FocusInfo::default(), |cx| Spinner::new("s").render(cx));
    assert!(!anim.is_active(), "a view não é reconstruída para girar");
    let t0 = Instant::now();
    let mut t = build(div().child(e), 100.0, 100.0);
    assert_eq!(t.run_motion(t0, &mut FakeMeasurer).next, Some(Duration::ZERO), "girando pede pinturas");
    t.run_motion(t0 + Duration::from_millis(400), &mut FakeMeasurer);
    let i = t.find("s").unwrap();
    assert!((t.nodes[i].style.rotate - 0.5).abs() < 0.01, "meia volta na metade do tempo");
    let mut t = build::<V>(div(), 100.0, 100.0);
    assert_eq!(t.run_motion(t0, &mut FakeMeasurer).next, None, "fora da árvore para");
}

#[test]
fn rotated_icon_differs() {
    let a = crate::icon::raster::get_rotated("loader", 24, 0).unwrap();
    let b = crate::icon::raster::get_rotated("loader", 24, 5).unwrap();
    assert_ne!(a.id(), b.id());
    let px = |s: &ImageSource| (0..24).flat_map(|y| (0..24).map(move |x| (x, y))).map(|(x, y)| s.pending_pixel(x, y).unwrap()[3] as u32).collect::<Vec<_>>();
    assert_ne!(px(&a), px(&b));
}

#[test]
fn indeterminate_span_entra_pela_esquerda_e_sai_pela_direita() {
    let w = INDETERMINATE_WIDTH;
    assert_eq!(indeterminate_span(Some(0.0)), (-w, w));
    assert_eq!(indeterminate_span(Some(1.0)), (100.0, w));
    assert_eq!(indeterminate_span(Some(2.0)).0, 100.0, "fase presa em 0..1");
    let (l, _) = indeterminate_span(None);
    assert!(l > 0.0 && l + w < 100.0, "parada: parcial dentro do trilho");
}

#[test]
fn indeterminate_anima_em_laco_e_ignora_value() {
    let mut anim = Animator::default();
    anim.begin();
    let e = with_cx(&mut anim, FocusInfo::default(), |cx| Progress::new("p").value(80.0).indeterminate().render(cx));
    assert!(!anim.is_active(), "a view não é reconstruída para deslizar");
    let mut t = build(div().w(200.0).child(e), 300.0, 100.0);
    let t0 = Instant::now();
    let x = |t: &crate::Tree<V>| t.rect(t.find(Progress::<V>::fill_id("p")).unwrap()).origin.x;
    t.run_motion(t0, &mut FakeMeasurer);
    let start = x(&t);
    assert_eq!(start, -200.0 * INDETERMINATE_WIDTH / 100.0, "entra pela esquerda");
    // Ainda fora do trilho: o recorte é do pai, então os quadros continuam vindo.
    assert!(t.run_motion(t0 + Duration::from_millis(600), &mut FakeMeasurer).next.is_some());
    assert!(x(&t) > start);
    assert_eq!(t.rect(t.find(Progress::<V>::fill_id("p")).unwrap()).size.width, 200.0 * INDETERMINATE_WIDTH / 100.0);
}

#[test]
fn indeterminate_com_reduce_motion_fica_parado() {
    let mut anim = Animator::default();
    anim.set_reduce_motion(true);
    anim.begin();
    let e = with_cx(&mut anim, FocusInfo::default(), |cx| Progress::new("p").indeterminate().render(cx));
    assert!(!anim.is_active() && anim.next_frame().is_none(), "sem frames");
    let t = build(div().w(200.0).child(e), 300.0, 100.0);
    let r = t.rect(t.find(Progress::<V>::fill_id("p")).unwrap());
    assert_eq!(r.size.width, 80.0);
    assert!(r.origin.x > 0.0 && r.origin.x + r.size.width < 200.0);
}

#[test]
fn determinado_nao_anima_em_laco() {
    let mut anim = Animator::default();
    anim.begin();
    with_cx(&mut anim, FocusInfo::default(), |cx| Progress::new("p").value(0.0).render(cx));
    assert!(!anim.is_active());
}

#[test]
fn spinner_com_reduce_motion_nao_agenda_frames() {
    // Auditoria de reduce_motion: todo `animate_loop` do crate (Spinner, Progress indeterminado,
    // pontos do ChatPanel, pulso do TreeView) cai no laço do Animator, que fica parado.
    let mut anim = Animator::default();
    anim.set_reduce_motion(true);
    anim.begin();
    with_cx(&mut anim, FocusInfo::default(), |cx| Spinner::new("s").render(cx));
    assert!(!anim.is_active() && anim.next_frame().is_none());
}
