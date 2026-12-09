//! Arquivos arrastados do SO: alvo sob o ponto, o mais interno ganha, hover e saída — sem GPU.
use crate::layout::FakeMeasurer;
use crate::prelude::*;
use crate::{point, size, ElementId, TextStyle, Tree};
use std::path::PathBuf;

#[derive(Default)]
struct V {
    drops: Vec<(String, Vec<PathBuf>, f32)>,
}

fn build(root: Element<V>) -> Tree<V> {
    let mut t = Tree::new();
    t.rebuild(root, &TextStyle::default(), size(300.0, 300.0), &mut FakeMeasurer);
    t
}

/// Alvo "a" em y 0..100 com alvo interno "in" (x 60..100, y 0..40); "off" desabilitado em
/// y 100..150; nada em y 150..300.
fn scene() -> Element<V> {
    div()
        .flex_col()
        .child(
            div()
                .id("a")
                .w(100.0)
                .h(100.0)
                .flex_shrink_0()
                .on_file_drop(|v: &mut V, ev, _| v.drops.push(("a".into(), ev.paths.clone(), ev.local.y)))
                .child(div().absolute().top(0.0).left(60.0).w(40.0).h(40.0).id("in").on_file_drop(|v: &mut V, ev, _| v.drops.push(("in".into(), ev.paths.clone(), 0.0)))),
        )
        .child(div().id("off").w(100.0).h(50.0).flex_shrink_0().disabled(true).on_file_drop(|v: &mut V, _, _| v.drops.push(("off".into(), vec![], 0.0))))
}

fn paths() -> Vec<PathBuf> {
    vec![PathBuf::from("/tmp/relatório ç.txt"), PathBuf::from("C:\\Users\\日本\\a,b.csv")]
}

#[test]
fn drop_vai_para_o_alvo_sob_o_ponto() {
    let mut t = build(scene());
    let mut v = V::default();
    let mut cx = EventCx::default();
    assert!(t.file_drop(point(10.0, 30.0), paths(), &mut v, &mut cx));
    assert_eq!(v.drops, vec![("a".to_string(), paths(), 30.0)]);
}

#[test]
fn alvo_mais_interno_ganha() {
    let mut t = build(scene());
    let mut v = V::default();
    t.file_drop(point(80.0, 10.0), paths(), &mut v, &mut EventCx::default());
    assert_eq!(v.drops.len(), 1);
    assert_eq!(v.drops[0].0, "in");
}

#[test]
fn fora_de_alvo_ou_desabilitado_nao_entrega() {
    let mut t = build(scene());
    let mut v = V::default();
    assert!(!t.file_drop(point(10.0, 120.0), paths(), &mut v, &mut EventCx::default()));
    assert!(!t.file_drop(point(10.0, 250.0), paths(), &mut v, &mut EventCx::default()));
    assert!(v.drops.is_empty());
}

#[test]
fn hover_mostra_o_alvo_e_leave_limpa() {
    let mut t = build(scene());
    assert!(t.file_drag_info().is_none());
    assert!(t.file_hover(point(10.0, 30.0), paths()), "começou: reconstruir");
    let info = t.file_drag_info().unwrap();
    assert_eq!(info.over, Some(ElementId::from("a")));
    assert_eq!(info.paths, paths());
    assert!(!t.file_hover(point(12.0, 31.0), paths()), "mesmo alvo: nada a reconstruir");
    assert!(t.file_hover(point(80.0, 10.0), paths()), "trocou de alvo");
    assert_eq!(t.file_drag_info().unwrap().over, Some(ElementId::from("in")));
    assert!(t.file_hover(point(10.0, 250.0), paths()));
    assert_eq!(t.file_drag_info().unwrap().over, None);
    assert!(t.file_leave());
    assert!(t.file_drag_info().is_none());
    assert!(!t.file_leave());
}

#[test]
fn drop_encerra_o_hover() {
    let mut t = build(scene());
    let mut v = V::default();
    t.file_hover(point(10.0, 30.0), paths());
    t.file_drop(point(10.0, 30.0), paths(), &mut v, &mut EventCx::default());
    assert!(t.file_drag_info().is_none());
}
