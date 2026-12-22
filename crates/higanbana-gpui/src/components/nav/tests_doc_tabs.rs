//! DocTabsState: navegação, fechar (e a nova ativa), lotes, fixadas, mover e renomear.
use super::doc_tabs_state::{drag_shift, DocTabsState, TabPlacement};
use super::document_tabs::reveal_offset;
use crate::Rect;

fn st(n: u64) -> DocTabsState {
    DocTabsState::with_tabs(1..=n)
}

#[test]
fn with_tabs_activates_first() {
    let s = st(3);
    assert_eq!(s.order, [1, 2, 3]);
    assert_eq!(s.active, Some(1));
    assert_eq!(DocTabsState::new().active, None);
}

#[test]
fn next_and_prev_wrap() {
    let mut s = st(3);
    assert_eq!(s.next(), Some(2));
    assert_eq!(s.next(), Some(3));
    assert_eq!(s.next(), Some(1), "dá a volta no fim");
    assert_eq!(s.prev(), Some(3), "dá a volta no começo");
    assert_eq!(s.prev(), Some(2));
    assert_eq!(DocTabsState::new().next(), None);
}

#[test]
fn next_without_active_goes_to_first_and_prev_to_last() {
    let mut s = st(3);
    s.active = None;
    assert_eq!(s.next(), Some(1));
    s.active = None;
    assert_eq!(s.prev(), Some(3));
}

#[test]
fn select_index_and_last() {
    let mut s = st(4);
    assert_eq!(s.select_index(2), Some(3));
    assert_eq!(s.active, Some(3));
    assert_eq!(s.select_index(9), None, "fora do intervalo");
    assert_eq!(s.active, Some(3), "não mexe na ativa");
    assert_eq!(s.select_last(), Some(4));
    assert!(s.select(1));
    assert!(!s.select(1), "já ativa");
    assert!(!s.select(42), "não existe");
}

#[test]
fn close_active_picks_right_neighbor_then_left() {
    let mut s = st(3);
    s.select(2);
    assert!(s.close(2));
    assert_eq!(s.active, Some(3), "vizinha da direita");
    assert!(s.close(3));
    assert_eq!(s.active, Some(1), "última: vizinha da esquerda");
    assert!(s.close(1));
    assert_eq!(s.active, None);
    assert!(!s.close(1), "já fechada");
}

#[test]
fn close_inactive_keeps_active() {
    let mut s = st(3);
    s.select(3);
    s.close(1);
    assert_eq!(s.order, [2, 3]);
    assert_eq!(s.active, Some(3));
}

#[test]
fn close_clears_rename_menu_and_pin() {
    let mut s = st(3);
    s.set_pinned(2, true);
    s.start_rename(2, "dois");
    s.menu_tab = Some(2);
    s.close(2);
    assert!(s.renaming.is_none());
    assert_eq!(s.menu_tab, None);
    assert!(s.pinned.is_empty());
}

#[test]
fn close_others_keeps_pinned_and_activates_target() {
    let mut s = st(5);
    s.set_pinned(4, true); // ordem: 4 1 2 3 5
    s.select(1);
    let gone = s.close_others(3);
    assert_eq!(gone, [1, 2, 5]);
    assert_eq!(s.order, [4, 3]);
    assert_eq!(s.active, Some(3));
    assert!(s.close_others(99).is_empty());
}

#[test]
fn close_right_only_unpinned_to_the_right() {
    let mut s = st(5);
    s.select(5);
    let gone = s.close_right(2);
    assert_eq!(gone, [3, 4, 5]);
    assert_eq!(s.order, [1, 2]);
    assert_eq!(s.active, Some(2), "a ativa fechou: fica a de origem");
    let mut s = st(4);
    s.select(1);
    s.close_right(2);
    assert_eq!(s.active, Some(1), "ativa à esquerda não muda");
    assert!(s.close_right(2).is_empty(), "nada à direita");
}

#[test]
fn others_of_and_right_of_preview() {
    let mut s = st(4);
    s.set_pinned(1, true);
    assert_eq!(s.others_of(2), [3, 4]);
    assert_eq!(s.right_of(3), [4]);
    assert!(s.right_of(77).is_empty());
}

#[test]
fn pin_moves_to_group_end_and_unpin_to_rest_start() {
    let mut s = st(4);
    assert!(s.set_pinned(3, true));
    assert_eq!(s.order, [3, 1, 2, 4]);
    assert!(s.set_pinned(4, true));
    assert_eq!(s.order, [3, 4, 1, 2]);
    assert_eq!(s.pinned_count(), 2);
    assert!(!s.set_pinned(4, true), "já fixada");
    assert!(s.set_pinned(3, false));
    assert_eq!(s.order, [4, 3, 1, 2]);
    assert!(!s.is_pinned(3));
    assert!(!s.set_pinned(9, true));
}

#[test]
fn move_tab_within_group() {
    let mut s = st(4);
    assert_eq!(s.move_tab(0, 2), Some(2));
    assert_eq!(s.order, [2, 3, 1, 4]);
    assert_eq!(s.move_tab(3, 0), Some(0));
    assert_eq!(s.order, [4, 2, 3, 1]);
    assert_eq!(s.move_tab(1, 1), None, "mesmo lugar");
    assert_eq!(s.move_tab(9, 0), None, "origem inválida");
    assert_eq!(s.move_tab(0, 99), Some(3), "preso ao fim");
}

#[test]
fn move_tab_respects_pinned_group() {
    let mut s = st(5);
    s.set_pinned(1, true);
    s.set_pinned(2, true); // 1 2 | 3 4 5
    assert_eq!(s.move_tab(4, 0), Some(2), "não entra nas fixadas");
    assert_eq!(s.order, [1, 2, 5, 3, 4]);
    assert_eq!(s.move_tab(0, 4), Some(1), "fixada não sai do grupo");
    assert_eq!(s.order, [2, 1, 5, 3, 4]);
    assert_eq!(s.move_tab(1, 1), None);
}

#[test]
fn open_inserts_after_active_and_after_pinned() {
    let mut s = st(3);
    s.select(2);
    s.open(10);
    assert_eq!(s.order, [1, 2, 10, 3]);
    assert_eq!(s.active, Some(10));
    s.open(1);
    assert_eq!(s.order.len(), 4, "já aberta: só ativa");
    assert_eq!(s.active, Some(1));
    let mut s = st(2);
    s.set_pinned(2, true); // 2 | 1
    s.active = None;
    s.open(7);
    assert_eq!(s.order, [2, 1, 7]);
    let mut s = DocTabsState::new();
    s.push(5);
    s.push(6);
    assert_eq!(s.active, Some(5));
}

#[test]
fn placement_end_opens_last_and_items_follow_the_order() {
    let mut s = st(3).with_placement(TabPlacement::End);
    s.open(10);
    assert_eq!(s.order, [1, 2, 3, 10]);
    assert_eq!(s.active, Some(10));
    s.placement = TabPlacement::AfterActive;
    s.select(1);
    s.open(11);
    assert_eq!(s.order, [1, 11, 2, 3, 10]);
    let mut docs = vec![(99, "sem aba"), (10, "dez"), (2, "dois"), (11, "onze")];
    s.sort_items(&mut docs, |d| d.0);
    assert_eq!(docs.iter().map(|d| d.0).collect::<Vec<_>>(), [11, 2, 10, 99]);
}

#[test]
fn rename_commit_trims_and_cancel() {
    let mut s = st(2);
    s.start_rename(2, "velho");
    assert_eq!(s.renaming_id(), Some(2));
    s.renaming.as_mut().unwrap().1.set_text("  novo ");
    assert_eq!(s.commit_rename(), Some((2, "novo".into())));
    assert!(s.renaming.is_none());
    s.start_rename(1, "x");
    s.renaming.as_mut().unwrap().1.set_text("   ");
    assert_eq!(s.commit_rename(), None, "vazio = cancelado");
    s.start_rename(1, "x");
    s.cancel_rename();
    assert!(s.renaming.is_none());
    s.start_rename(99, "x");
    assert!(s.renaming.is_none(), "aba inexistente");
}

#[test]
fn drop_index_before_and_after() {
    let s = st(4);
    assert_eq!(s.drop_index(0, 2, false), 1);
    assert_eq!(s.drop_index(0, 2, true), 2);
    assert_eq!(s.drop_index(3, 1, false), 1);
    assert_eq!(s.drop_index(3, 1, true), 2);
}

#[test]
fn drag_shift_opens_room() {
    // Arrastando 0 para 2: 1 e 2 recuam a largura dela.
    assert_eq!(drag_shift(1, 0, 2, 80.0), -80.0);
    assert_eq!(drag_shift(2, 0, 2, 80.0), -80.0);
    assert_eq!(drag_shift(3, 0, 2, 80.0), 0.0);
    // Arrastando 3 para 1: 1 e 2 avançam.
    assert_eq!(drag_shift(1, 3, 1, 50.0), 50.0);
    assert_eq!(drag_shift(2, 3, 1, 50.0), 50.0);
    assert_eq!(drag_shift(0, 3, 1, 50.0), 0.0);
    assert_eq!(drag_shift(3, 3, 1, 50.0), 0.0, "a arrastada não desliza");
}

#[test]
fn reveal_offset_scrolls_minimally() {
    let view = Rect::new(100.0, 0.0, 300.0, 36.0);
    assert_eq!(reveal_offset(50.0, view, Rect::new(150.0, 0.0, 80.0, 36.0)), 50.0, "já visível");
    assert_eq!(reveal_offset(50.0, view, Rect::new(80.0, 0.0, 80.0, 36.0)), 30.0, "à esquerda");
    assert_eq!(reveal_offset(0.0, view, Rect::new(380.0, 0.0, 80.0, 36.0)), 60.0, "à direita");
    assert_eq!(reveal_offset(0.0, view, Rect::new(150.0, 0.0, 400.0, 36.0)), 50.0, "maior que a vista: alinha o começo");
}
