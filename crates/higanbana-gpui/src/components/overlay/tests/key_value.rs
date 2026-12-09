//! KeyValueList: adicionar foca a chave nova, remover, editar e reordenar arrastando a alça.
use super::{center, click, Harness};
use crate::components::{Component, KeyValueList, KeyValueState};
use crate::prelude::*;
use crate::{point, Modifiers, MouseButton, Tree};

#[derive(Default)]
struct V {
    kv: KeyValueState,
    changes: u32,
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    h.frame(t, |cx| {
        let l = KeyValueList::new("env", &v.kv, |v: &mut V| &mut v.kv).on_change(|v: &mut V, _| v.changes += 1).render(cx);
        div().size_full().p(10.0).flex_col().child(l)
    });
}

fn keys(v: &V) -> Vec<String> {
    v.kv.rows().iter().map(|r| r.key.text().to_owned()).collect()
}

#[test]
fn add_focuses_new_key_and_remove_drops_row() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V { kv: KeyValueState::from_pairs([("A", "1")]), ..V::default() });
    frame(&mut h, &mut t, &v);
    let p = center(&t, KeyValueList::<V>::add_id("env"));
    let cx = click(&mut t, &mut v, p);
    assert_eq!(v.kv.len(), 2);
    let new = v.kv.rows()[1].id();
    frame(&mut h, &mut t, &v);
    let mut cx2 = EventCx::default();
    let want = KeyValueList::<V>::field_id("env", new, false);
    assert!(matches!(cx.focus, Some(crate::cx::FocusRequest::Focus(f)) if f == want), "foco pedido na chave nova");
    t.focus(want);
    t.char_input('B', &mut v, &mut cx2);
    assert_eq!(keys(&v), ["A", "B"]);
    let p = center(&t, KeyValueList::<V>::remove_id("env", v.kv.rows()[0].id()));
    click(&mut t, &mut v, p);
    assert_eq!(keys(&v), ["B"]);
    assert_eq!(v.kv.rows()[0].id(), new);
    assert_eq!(v.changes, 3, "adicionar, editar e remover avisam");
}

#[test]
fn drag_handle_reorders_rows() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V { kv: KeyValueState::from_pairs([("a", ""), ("b", ""), ("c", "")]), ..V::default() });
    frame(&mut h, &mut t, &v);
    let ids: Vec<u64> = v.kv.rows().iter().map(|r| r.id()).collect();
    let grip = center(&t, KeyValueList::<V>::handle_id("env", ids[0]));
    let last = t.rect(t.find(KeyValueList::<V>::row_id("env", ids[2])).unwrap());
    let below = point(grip.x, last.origin.y + last.size.height * 0.8);
    let (mut cx, m) = (EventCx::default(), Modifiers::default());
    t.mouse_down(grip, MouseButton::Left, m, &mut v, &mut cx);
    t.pointer_move(point(grip.x, grip.y + 20.0), m, &mut v, &mut cx);
    t.pointer_move(below, m, &mut v, &mut cx);
    frame(&mut h, &mut t, &v);
    t.pointer_move(below, m, &mut v, &mut cx);
    t.mouse_up(below, MouseButton::Left, m, &mut v, &mut cx);
    assert_eq!(keys(&v), ["b", "c", "a"]);
    assert_eq!(v.changes, 1);
}
