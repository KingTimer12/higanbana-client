//! `Axis1D`: faixa visível em O(1)/O(log n), comparada com a varredura linear.
use super::{visible_range, Axis1D, VirtualList};
use crate::anim::Animator;
use crate::components::form::test_util::with_cx;
use crate::element::ElementId;
use crate::prelude::*;

struct V;

/// Os dois modos e o legado concordam.
fn mesmos(sizes: &[f32], gap: f32, offset: f32, view: f32) {
    let legado = visible_range(sizes, gap, offset, view);
    let var = Axis1D::from_sizes(sizes, gap).visible_range(offset, view, 1.0);
    assert_eq!((var.start, var.end), (legado.start, legado.end), "variável @ {offset}");
    assert!((var.top - legado.top).abs() < 1e-3 && (var.total - legado.total).abs() < 1e-3);
    if let Some(&h) = sizes.first()
        && sizes.iter().all(|&s| s == h) {
            let uni = Axis1D::uniform(sizes.len(), h, gap).visible_range(offset, view, 1.0);
            assert_eq!((uni.start, uni.end), (legado.start, legado.end), "uniforme @ {offset}");
            assert!((uni.top - legado.top).abs() < 1e-3 && (uni.total - legado.total).abs() < 1e-3);
        }
}

#[test]
fn vazio_nos_dois_modos() {
    for a in [Axis1D::uniform(0, 40.0, 2.0), Axis1D::from_sizes(&[], 2.0)] {
        let r = a.visible_range(0.0, 400.0, 1.0);
        assert_eq!((r.start, r.end, r.total), (0, 0, 0.0));
        assert_eq!(a.index_at(10.0), 0);
        assert_eq!(a.offset(5), 0.0);
    }
}

#[test]
fn concorda_com_a_varredura() {
    let uni = vec![40.0; 1000];
    let var: Vec<f32> = (0..500).map(|i| 10.0 + (i % 7) as f32 * 5.0).collect();
    for off in [0.0, 1.0, 39.0, 40.0, 41.0, 2000.0, 39_600.0, 50_000.0, -100.0] {
        for gap in [0.0, 3.0] {
            mesmos(&uni, gap, off, 400.0);
            mesmos(&var, gap, off, 400.0);
        }
    }
}

#[test]
fn fim_da_lista() {
    let a = Axis1D::uniform(100, 10.0, 0.0);
    let r = a.visible_range(900.0, 100.0, 1.0);
    assert_eq!((r.start, r.end), (80, 100));
    let r = a.visible_range(5000.0, 100.0, 1.0);
    assert_eq!((r.start, r.end), (0, 0), "tudo acima da janela");
}

#[test]
fn gap_cai_no_proximo_item() {
    // Itens de 10 com espaço de 5: o item 1 ocupa 15..25.
    for a in [Axis1D::uniform(3, 10.0, 5.0), Axis1D::from_sizes(&[10.0; 3], 5.0)] {
        assert_eq!(a.index_at(9.9), 0);
        assert_eq!(a.index_at(12.0), 1, "no espaço: o seguinte");
        assert_eq!(a.index_at(15.0), 1);
        assert_eq!(a.index_at(100.0), 3);
        assert_eq!(a.offset(2), 30.0);
        assert_eq!(a.size(1), 10.0);
        assert_eq!(a.total(), 40.0);
    }
}

#[test]
fn overscan_alarga_a_faixa() {
    let a = Axis1D::uniform(1000, 10.0, 0.0);
    let r = a.visible_range(1000.0, 100.0, 0.0);
    assert_eq!((r.start, r.end, r.top), (100, 110, 1000.0));
    let r = a.visible_range(1000.0, 100.0, 2.0);
    assert_eq!((r.start, r.end), (80, 130));
    let v = Axis1D::from_sizes(&[10.0; 1000], 0.0).visible_range(1000.0, 100.0, 2.0);
    assert_eq!((v.start, v.end), (80, 130));
}

#[test]
fn uniform_renderiza_so_a_faixa() {
    let mut anim = Animator::default();
    let mut chamados = Vec::new();
    with_cx::<V, _>(&mut anim, |cx| {
        cx.scroll = vec![(ElementId::from("l"), 40_000_000.0, 40_000_000.0)];
        cx.scroll_view = vec![(ElementId::from("l"), 400.0, crate::geometry::size(100.0, 400.0))];
        let _ = VirtualList::uniform("l", 1_000_000, 40.0).render(cx, |i, _| {
            chamados.push(i);
            div().h(40.0)
        });
    });
    assert_eq!(chamados.first(), Some(&999_990));
    assert_eq!(chamados.last(), Some(&999_999));
}

#[test]
fn axis_renderiza_so_a_faixa() {
    let mut anim = Animator::default();
    let mut chamados = Vec::new();
    let eixo = Axis1D::from_sizes(&vec![40.0; 1000], 0.0);
    with_cx::<V, _>(&mut anim, |cx| {
        cx.scroll = vec![(ElementId::from("l"), 2000.0, 39_600.0)];
        cx.scroll_view = vec![(ElementId::from("l"), 400.0, crate::geometry::size(100.0, 400.0))];
        let _ = VirtualList::axis("l", eixo.clone()).render(cx, |i, _| {
            chamados.push(i);
            div().h(40.0)
        });
    });
    assert_eq!((chamados.first(), chamados.len()), (Some(&40), 30));
}
