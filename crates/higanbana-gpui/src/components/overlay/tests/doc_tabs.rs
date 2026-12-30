//! DocumentTabs: clique ativa, fechar (botão, meio, veto), renomear, menu, arraste e lista.
use super::{center, click, key, Harness};
use crate::components::{Component, ContextMenu, DocTab, DocTabsState, DocumentTabs, MenuItem};
use crate::prelude::*;
use crate::{point, Modifiers, MouseButton, Tree};
use std::time::Duration;

const ID: &str = "docs";

#[derive(Default)]
struct V {
    s: DocTabsState,
    veto: bool,
    selected: Vec<u64>,
    closed: Vec<u64>,
    renamed: Vec<(u64, String)>,
    reordered: Vec<(u64, usize)>,
    pinned: Vec<(u64, bool)>,
    batch: bool,
    batches: Vec<Vec<u64>>,
    saved: Vec<u64>,
}

fn v(n: u64) -> V {
    V { s: DocTabsState::with_tabs(1..=n), ..V::default() }
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    h.frame(t, |cx| {
        let tabs = (1..=20u64).map(|i| DocTab::new(i, format!("doc{i}.rs")).icon("code").unsaved(i == 2));
        let e = DocumentTabs::new(ID, &v.s, |v: &mut V| &mut v.s)
            .tabs(tabs)
            .on_select(|v: &mut V, t, _| v.selected.push(t))
            .on_close(|v: &mut V, t, _| {
                v.closed.push(t);
                !v.veto
            })
            .on_rename(|v: &mut V, t, n, _| v.renamed.push((t, n)))
            .on_reorder(|v: &mut V, t, i, _| v.reordered.push((t, i)))
            .on_pin(|v: &mut V, t, p, _| v.pinned.push((t, p)))
            .menu_items(|t| vec![MenuItem::action("Salvar", move |v: &mut V, _| v.saved.push(t))]);
        let e = if v.batch {
            e.on_close_many(|v: &mut V, ids, _| {
                v.batches.push(ids.to_vec());
                !v.veto
            })
        } else {
            e
        };
        let e = e.render(cx);
        div().size_full().flex_col().child(e)
    });
}

fn settle(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    for _ in 0..3 {
        h.advance(500);
        frame(h, t, v);
    }
}

fn tab(id: u64) -> crate::ElementId {
    DocumentTabs::<V>::tab_id(ID, id)
}

#[test]
fn click_selects_and_close_button_closes() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), v(3));
    settle(&mut h, &mut t, &v);
    { let p = center(&t, tab(2)); click(&mut t, &mut v, p); }
    assert_eq!(v.s.active, Some(2));
    assert_eq!(v.selected, [2]);
    settle(&mut h, &mut t, &v);
    { let p = center(&t, DocumentTabs::<V>::close_id(ID, 2)); click(&mut t, &mut v, p); }
    assert_eq!(v.s.order, [1, 3]);
    assert_eq!(v.s.active, Some(3));
    assert_eq!(v.selected, [2, 3], "nova ativa avisada");
}

#[test]
fn unsaved_dot_shows_when_not_active() {
    let (mut h, mut t, v) = (Harness::new(), Tree::new(), v(3));
    settle(&mut h, &mut t, &v);
    assert!(t.find(DocumentTabs::<V>::dot_id(ID, 2)).is_some());
    assert!(t.find(DocumentTabs::<V>::close_id(ID, 2)).is_none(), "fechar só na ativa/hover");
    assert!(t.find(DocumentTabs::<V>::close_id(ID, 1)).is_some());
}

#[test]
fn middle_click_closes_and_veto_keeps() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), v(3));
    settle(&mut h, &mut t, &v);
    let p = center(&t, tab(3));
    let mut cx = EventCx::default();
    t.mouse_down(p, MouseButton::Middle, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.s.order, [1, 2]);
    settle(&mut h, &mut t, &v);
    v.veto = true;
    let p = center(&t, tab(2));
    t.mouse_down(p, MouseButton::Middle, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.s.order, [1, 2], "vetado");
    assert_eq!(v.closed, [3, 2]);
}

#[test]
fn closed_tab_collapses_then_disappears() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), v(3));
    settle(&mut h, &mut t, &v);
    let w0 = t.rect(t.find(tab(2)).unwrap()).size.width;
    assert!(w0 > 0.0);
    v.s.close(2);
    frame(&mut h, &mut t, &v);
    assert_eq!(v.s.ghosts.borrow().len(), 1, "colapsando");
    settle(&mut h, &mut t, &v);
    assert!(v.s.ghosts.borrow().is_empty());
    v.s.open(9);
    frame(&mut h, &mut t, &v);
    let w = t.rect(t.find(tab(9)).unwrap()).size.width;
    settle(&mut h, &mut t, &v);
    let full = t.rect(t.find(tab(9)).unwrap()).size.width;
    assert!(w < full, "aba nova nasce estreita: {w} < {full}");
}

#[test]
fn double_click_renames_enter_commits_escape_cancels() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), v(2));
    settle(&mut h, &mut t, &v);
    let p = center(&t, tab(1));
    let mut cx = EventCx::default();
    let m = Modifiers::default();
    for k in 0..2 {
        t.mouse_down(p, MouseButton::Left, m, &mut v, &mut cx);
        t.mouse_up_at(p, MouseButton::Left, m, &mut v, &mut cx, h.now + Duration::from_millis(50 * k));
    }
    assert_eq!(v.s.renaming_id(), Some(1));
    settle(&mut h, &mut t, &v);
    let f = DocumentTabs::<V>::rename_id(ID);
    t.focus(f);
    for c in "novo".chars() {
        t.char_input(c, &mut v, &mut cx);
    }
    t.key_down(&key(Key::Enter), &mut v, &mut cx);
    assert_eq!(v.renamed, [(1, "novo".to_string())]);
    v.s.start_rename(2, "x");
    settle(&mut h, &mut t, &v);
    t.focus(f);
    t.key_down(&key(Key::Escape), &mut v, &mut cx);
    assert!(v.s.renaming.is_none());
    assert_eq!(v.renamed.len(), 1, "Esc não confirma");
}

#[test]
fn context_menu_close_others_and_pin() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), v(4));
    settle(&mut h, &mut t, &v);
    let rc = |t: &mut Tree<V>, v: &mut V, id| {
        let p = center(t, tab(id));
        let mut cx = EventCx::default();
        t.mouse_down(p, MouseButton::Right, Modifiers::default(), v, &mut cx);
        t.mouse_up(p, MouseButton::Right, Modifiers::default(), v, &mut cx);
    };
    rc(&mut t, &mut v, 3);
    assert_eq!(v.s.menu_tab, Some(3));
    settle(&mut h, &mut t, &v);
    let menu = DocumentTabs::<V>::menu_id(ID);
    { let p = center(&t, ContextMenu::<V>::item_id(menu, 0, 4)); click(&mut t, &mut v, p); }
    assert_eq!(v.pinned, [(3, true)]);
    assert_eq!(v.s.order, [3, 1, 2, 4]);
    settle(&mut h, &mut t, &v);
    rc(&mut t, &mut v, 1);
    settle(&mut h, &mut t, &v);
    { let p = center(&t, ContextMenu::<V>::item_id(menu, 0, 1)); click(&mut t, &mut v, p); }
    assert_eq!(v.s.order, [3, 1], "fixada fica");
    assert_eq!(v.s.active, Some(1));
}

/// Abre o menu da aba `id` e clica no item `i`.
fn pick(h: &mut Harness, t: &mut Tree<V>, v: &mut V, id: u64, i: usize) {
    settle(h, t, v);
    let (p, mut cx) = (center(t, tab(id)), EventCx::default());
    t.mouse_down(p, MouseButton::Right, Modifiers::default(), v, &mut cx);
    t.mouse_up(p, MouseButton::Right, Modifiers::default(), v, &mut cx);
    settle(h, t, v);
    let p = center(t, ContextMenu::<V>::item_id(DocumentTabs::<V>::menu_id(ID), 0, i));
    click(t, v, p);
}

#[test]
fn close_batch_asks_once_and_veto_keeps_all() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), v(5));
    v.batch = true;
    v.veto = true;
    pick(&mut h, &mut t, &mut v, 3, 1);
    assert_eq!(v.batches, [vec![1, 2, 4, 5]]);
    assert_eq!((v.s.order.len(), v.s.active), (5, Some(1)), "vetado: nada muda");
    v.veto = false;
    pick(&mut h, &mut t, &mut v, 3, 2);
    assert_eq!(v.batches[1], [4, 5]);
    assert_eq!((v.s.order.clone(), v.s.active), (vec![1, 2, 3], Some(1)), "a ativa à esquerda fica");
    assert!(v.selected.is_empty());
    pick(&mut h, &mut t, &mut v, 2, 1);
    assert_eq!((v.s.order.clone(), v.s.active), (vec![2], Some(2)));
    assert_eq!(v.selected, [2], "um aviso só");
    assert!(v.closed.is_empty(), "on_close não roda no lote");
}

#[test]
fn app_items_go_after_the_default_ones() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), v(3));
    // fechar, outras, à direita, —, fixar, renomear, —, Salvar
    pick(&mut h, &mut t, &mut v, 2, 7);
    assert_eq!(v.saved, [2]);
}

#[test]
fn drag_reorders_tabs() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), v(3));
    settle(&mut h, &mut t, &v);
    let a = center(&t, tab(1));
    let last = t.rect(t.find(tab(3)).unwrap());
    let to = point(last.origin.x + last.size.width * 0.8, a.y);
    let (mut cx, m) = (EventCx::default(), Modifiers::default());
    t.mouse_down(a, MouseButton::Left, m, &mut v, &mut cx);
    t.pointer_move(point(a.x + 20.0, a.y), m, &mut v, &mut cx);
    t.pointer_move(to, m, &mut v, &mut cx);
    frame(&mut h, &mut t, &v);
    t.pointer_move(to, m, &mut v, &mut cx);
    t.mouse_up(to, MouseButton::Left, m, &mut v, &mut cx);
    assert_eq!(v.s.order, [2, 3, 1]);
    assert_eq!(v.reordered, [(1, 2)]);
}

#[test]
fn all_tabs_combobox_searches_and_selects() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), v(20));
    settle(&mut h, &mut t, &v);
    // O Harness não preenche a rolagem do layout, então as setas não são verificadas aqui.
    { let p = center(&t, DocumentTabs::<V>::all_id(ID)); click(&mut t, &mut v, p); }
    assert!(v.s.all.is_open());
    settle(&mut h, &mut t, &v);
    for c in "doc17".chars() {
        t.char_input(c, &mut v, &mut EventCx::default());
    }
    settle(&mut h, &mut t, &v);
    t.key_down(&key(Key::Enter), &mut v, &mut EventCx::default());
    assert_eq!(v.s.active, Some(17));
}

#[test]
fn empty_state_renders() {
    let (mut h, mut t, v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    assert!(t.find(DocumentTabs::<V>::scroll_id(ID)).is_none());
}

#[test]
fn faixa_de_cor_so_na_aba_que_tem() {
    let (mut h, mut t, v) = (Harness::new(), Tree::new(), v(2));
    let red = crate::rgb(0xff0000);
    h.frame(&mut t, |cx| {
        let tabs = DocumentTabs::new(ID, &v.s, |v: &mut V| &mut v.s).tab(DocTab::new(1, "a").color(red)).tab(DocTab::new(2, "b").color(None));
        div().size_full().flex_col().child(tabs.render(cx))
    });
    let strip = t.rect(t.find(DocumentTabs::<V>::color_id(ID, 1)).expect("faixa"));
    let tab = t.rect(t.find(DocumentTabs::<V>::tab_id(ID, 1)).unwrap());
    assert_eq!((strip.origin, strip.size.width), (tab.origin, tab.size.width));
    assert!(t.find(DocumentTabs::<V>::color_id(ID, 2)).is_none());
}

#[test]
fn alfinete_nao_come_o_titulo() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), v(2));
    v.s.set_pinned(1, true);
    settle(&mut h, &mut t, &v);
    let w = |t: &Tree<V>, id: u64| t.rect(t.find(DocumentTabs::<V>::tab_id(ID, id)).unwrap()).size.width;
    // Mesmo tamanho de título; a fixada tem o alfinete a mais.
    assert_eq!(w(&t, 1), w(&t, 2) + 18.0);
}
