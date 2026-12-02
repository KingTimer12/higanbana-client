//! TextArea e RichEditor na árvore sem GPU: altura pelo conteúdo, digitação, envio,
//! contador, rolagem, botões da barra, caixa de tarefa e edição de link.
use super::RichEditor;
use crate::anim::Animator;
use crate::components::basic::Component;
use crate::components::form::test_util::{build, key, paint, with_cx};
use crate::components::form::TextArea;
use crate::element::ElementId;
use crate::layout::FakeMeasurer;
use crate::prelude::*;
use crate::rich::{BlockKind, Mark};
use crate::{point, size, Modifiers, MouseButton, TextStyle, Tree};

#[derive(Default)]
struct V {
    s: RichTextState,
    sent: Vec<String>,
    changes: usize,
    links: Vec<String>,
}

fn area(v: &V, max_rows: Option<u32>) -> Element<V> {
    let mut a = Animator::default();
    with_cx(&mut a, |cx| {
        let mut e = TextArea::new("ta", &v.s, |v: &mut V| &mut v.s)
            .placeholder("Escreva")
            .rows(2)
            .max_length(40)
            .on_change(|v, _, _| v.changes += 1)
            .on_submit(|v, t, _| v.sent.push(t.to_owned()));
        if let Some(m) = max_rows {
            e = e.max_rows(m);
        }
        div().size_full().child(e.render(cx))
    })
}

fn rich(v: &V) -> Element<V> {
    let mut a = Animator::default();
    with_cx(&mut a, |cx| {
        let e = RichEditor::new("re", &v.s, |v: &mut V| &mut v.s)
            .on_change(|v, _| v.changes += 1)
            .on_link(|v, url, _| v.links.push(url.to_owned()))
            .render(cx);
        div().w(500.0).h(400.0).child(e)
    })
}

fn rebuild(t: &mut Tree<V>, e: Element<V>) {
    t.rebuild(e, &TextStyle::default(), size(500.0, 400.0), &mut FakeMeasurer);
}

fn height(t: &Tree<V>, id: &str) -> f32 {
    t.rect(t.find(id).expect("nó")).size.height
}

fn click(t: &mut Tree<V>, v: &mut V, id: ElementId) {
    let r = t.rect(t.find(id).expect("botão"));
    let p = point(r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height / 2.0);
    t.mouse_move(p);
    t.mouse_down(p, MouseButton::Left, Modifiers::default(), v, &mut EventCx::default());
    t.mouse_up(p, MouseButton::Left, Modifiers::default(), v, &mut EventCx::default());
}

#[test]
fn text_area_grows_between_rows_and_scrolls_after_max() {
    let mut v = V::default();
    let mut t = build(area(&v, Some(4)));
    let h0 = height(&t, "ta");
    t.focus("ta");
    for c in "um\ndois\ntrês".chars() {
        if c == '\n' {
            t.key_down(&key(Key::Enter), &mut v, &mut EventCx::default());
        } else {
            t.char_input(c, &mut v, &mut EventCx::default());
        }
    }
    rebuild(&mut t, area(&v, Some(4)));
    let h1 = height(&t, "ta");
    assert!(h1 > h0, "cresceu: {h0} -> {h1}");
    assert!(v.changes >= 10);
    for _ in 0..4 {
        t.key_down(&key(Key::Enter), &mut v, &mut EventCx::default());
        t.char_input('x', &mut v, &mut EventCx::default());
    }
    rebuild(&mut t, area(&v, Some(4)));
    let h2 = height(&t, "ta");
    assert!((h2 - h1).abs() < 40.0, "parou em 4 linhas: {h1} -> {h2}");
    let r = paint(&t);
    assert!(r.texts.iter().any(|x| x == "x"), "{:?}", r.texts);
    // Rola com a roda: o "um" sai de vista.
    let rect = t.rect(t.find("ta").unwrap());
    t.mouse_move(point(rect.origin.x + 20.0, rect.origin.y + 20.0));
    assert!(t.scroll_by(0.0, 1.0, false) || t.scroll_by(0.0, -1.0, false));
}

#[test]
fn text_area_submit_counter_and_limit() {
    let mut v = V::default();
    let mut t = build(area(&v, None));
    t.focus("ta");
    for c in "olá".chars() {
        t.char_input(c, &mut v, &mut EventCx::default());
    }
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    t.key_down(&KeyEvent::new(Key::Enter, ctrl), &mut v, &mut EventCx::default());
    assert_eq!(v.sent, ["olá"]);
    assert_eq!(v.s.text(), "olá", "Ctrl+Enter não quebra linha");
    rebuild(&mut t, area(&v, None));
    let r = paint(&t);
    assert!(r.texts.iter().any(|x| x == "3/40"), "{:?}", r.texts);
    for _ in 0..60 {
        t.char_input('a', &mut v, &mut EventCx::default());
    }
    assert_eq!(v.s.char_count(), 40);
}

#[test]
fn placeholder_shows_when_empty() {
    let v = V::default();
    let r = paint(&build(area(&v, None)));
    assert!(r.texts.iter().any(|x| x == "Escreva"), "{:?}", r.texts);
}

#[test]
fn toolbar_buttons_format_blocks_and_marks() {
    let mut v = V { s: RichTextState::from_markdown("abc"), ..V::default() };
    let mut t = build(rich(&v));
    v.s.select_all();
    let id = ElementId::from("re");
    click(&mut t, &mut v, ElementId::from(("rich-b", id.0 as usize)));
    assert!(v.s.mark_active(Mark::Bold));
    assert_eq!(v.changes, 1);
    rebuild(&mut t, rich(&v));
    click(&mut t, &mut v, ElementId::from(("rich-ul", id.0 as usize)));
    assert_eq!(v.s.block().kind, BlockKind::Bullet);
    rebuild(&mut t, rich(&v));
    let r = paint(&t);
    assert!(r.texts.iter().any(|x| x == "•"), "{:?}", r.texts);
}

#[test]
fn clicking_todo_box_toggles_it() {
    let mut v = V { s: RichTextState::from_markdown("- [ ] tarefa"), ..V::default() };
    let mut t = build(rich(&v));
    // Caixa à esquerda do texto, na primeira linha.
    let view = v.s.view.borrow();
    let o = view.origin;
    drop(view);
    let p = point(o.x + 8.0, o.y + 8.0);
    t.mouse_move(p);
    t.mouse_down(p, MouseButton::Left, Modifiers::default(), &mut v, &mut EventCx::default());
    assert_eq!(v.s.block().kind, BlockKind::Todo(true));
    rebuild(&mut t, rich(&v));
    let r = paint(&t);
    assert!(r.texts.iter().any(|x| x == "✓"));
}

#[test]
fn ctrl_k_edits_link_and_ctrl_click_opens_it() {
    let mut v = V { s: RichTextState::from_markdown("site aqui"), ..V::default() };
    let mut t = build(rich(&v));
    t.focus("re");
    v.s.set_selection(5..9);
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    t.key_down(&KeyEvent::new(Key::Char('k'), ctrl), &mut v, &mut EventCx::default());
    assert!(v.s.link_editor_open());
    rebuild(&mut t, rich(&v));
    let id = ElementId::from("re");
    assert!(t.find(super::link_input_id(id)).is_some(), "campo da URL aparece");
    t.focus(super::link_input_id(id));
    for c in "https://x.dev".chars() {
        t.char_input(c, &mut v, &mut EventCx::default());
    }
    t.key_down(&key(Key::Enter), &mut v, &mut EventCx::default());
    assert!(!v.s.link_editor_open());
    assert_eq!(v.s.to_markdown(), "site [aqui](https://x.dev)");
    // Ctrl+clique no link chama on_link.
    rebuild(&mut t, rich(&v));
    let (x, y, _) = {
        let view = v.s.view.borrow();
        let l = view.layout.clone().unwrap();
        let (x, y, h) = l.caret(v.s.text(), 6);
        (view.origin.x + x + 2.0, view.origin.y + y + h / 2.0, h)
    };
    let p = point(x, y);
    t.mouse_move(p);
    t.mouse_down(p, MouseButton::Left, ctrl, &mut v, &mut EventCx::default());
    assert_eq!(v.links, ["https://x.dev"]);
}
