//! ColorSwatches: clique e setas escolhem, "sem cor" é uma opção como as outras.
use super::color_swatches::swatch_key;
use super::test_util::{build, key, paint, with_cx};
use super::ColorSwatches;
use crate::anim::Animator;
use crate::components::basic::Component;
use crate::prelude::*;
use crate::{point, Modifiers, MouseButton, Tree};

const PALETTE: [[u8; 3]; 2] = [[0x8B, 0x5C, 0xF6], [0x3B, 0x82, 0xF6]];

struct V(Option<[u8; 3]>, u32);

fn tree(v: &V, disabled: bool) -> Tree<V> {
    build(with_cx(&mut Animator::default(), |cx| {
        let s = ColorSwatches::new("cor", v.0.map(Into::into)).none().colors(PALETTE).disabled(disabled);
        let s = s.on_change(|v: &mut V, c, _| {
            v.0 = c.map(Color::to_rgb8);
            v.1 += 1;
        });
        div().items_start().child(s.render(cx))
    }))
}

fn click(t: &mut Tree<V>, v: &mut V, i: usize) {
    let r = t.rect(t.find(ColorSwatches::<V>::swatch_id("cor", i)).unwrap());
    let (p, m) = (point(r.origin.x + 11.0, r.origin.y + 11.0), Modifiers::default());
    t.mouse_down(p, MouseButton::Left, m, v, &mut EventCx::default());
    t.mouse_up(p, MouseButton::Left, m, v, &mut EventCx::default());
}

#[test]
fn keys_walk_and_start_at_the_first() {
    assert_eq!(swatch_key(Key::Right, None, 3), Some(0));
    assert_eq!(swatch_key(Key::Right, Some(0), 3), Some(1));
    assert_eq!(swatch_key(Key::End, Some(0), 3), Some(2));
    assert_eq!(swatch_key(Key::Enter, Some(0), 3), None);
    assert_eq!(swatch_key(Key::Right, None, 0), None, "paleta vazia");
}

#[test]
fn click_and_keys_pick_colors_and_none() {
    let mut v = V(None, 0);
    click(&mut tree(&v, false), &mut v, 2);
    assert_eq!(v.0, Some(PALETTE[1]), "os bytes voltam iguais");
    let mut t = tree(&v, false);
    t.focus("cor");
    t.key_down(&key(Key::Home), &mut v, &mut EventCx::default());
    assert_eq!(v.0, None);
    click(&mut tree(&v, false), &mut v, 0);
    assert_eq!(v.1, 2, "clicar na marcada não repete o aviso");
    click(&mut tree(&v, true), &mut v, 1);
    assert_eq!(v.1, 2, "desabilitado ignora");
}

#[test]
fn swatches_paint_their_colors() {
    let quads = paint(&tree(&V(None, 0), false)).quads;
    for c in PALETTE {
        assert!(quads.iter().any(|q| q.1 == c.into()));
    }
}
