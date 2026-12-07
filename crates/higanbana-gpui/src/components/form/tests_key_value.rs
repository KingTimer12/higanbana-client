//! KeyValueState: adicionar, remover, mover e índice final do arraste.
use super::{reorder_index, KeyValueState};

fn keys(s: &KeyValueState) -> Vec<String> {
    s.rows().iter().map(|r| r.key.text().to_owned()).collect()
}

#[test]
fn push_remove_and_pairs_skip_blank_rows() {
    let mut s = KeyValueState::from_pairs([("Host", "db"), ("Port", "5432")]);
    let blank = s.push("", "");
    assert_eq!(s.len(), 3);
    assert_eq!(s.pairs(), [("Host".to_owned(), "db".to_owned()), ("Port".to_owned(), "5432".to_owned())]);
    assert_eq!(s.index_of(blank), Some(2));
    assert!(s.remove(0).is_some());
    assert!(s.remove(9).is_none());
    assert_eq!(keys(&s), ["Port", ""]);
    assert_ne!(s.rows()[0].id(), blank, "ids não se repetem");
}

#[test]
fn reorder_index_accounts_for_removed_source() {
    // [a b c d]: arrastar a (0) para depois de c (2) => posição final 2.
    assert_eq!(reorder_index(0, 2, true), 2);
    assert_eq!(reorder_index(0, 2, false), 1);
    // d (3) para antes de b (1) => 1.
    assert_eq!(reorder_index(3, 1, false), 1);
    assert_eq!(reorder_index(3, 1, true), 2);
    assert_eq!(reorder_index(1, 1, true), 1, "sobre si mesmo não move");
}

#[test]
fn move_row_keeps_ids() {
    let mut s = KeyValueState::from_pairs([("a", ""), ("b", ""), ("c", ""), ("d", "")]);
    let id_a = s.rows()[0].id();
    s.move_row(0, reorder_index(0, 2, true));
    assert_eq!(keys(&s), ["b", "c", "a", "d"]);
    assert_eq!(s.index_of(id_a), Some(2));
    s.move_row(3, 0);
    assert_eq!(keys(&s), ["d", "b", "c", "a"]);
    s.move_row(0, 99);
    assert_eq!(keys(&s), ["b", "c", "a", "d"], "destino limitado ao fim");
}
