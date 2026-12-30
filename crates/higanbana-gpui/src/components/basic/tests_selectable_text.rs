//! SelectableText: arrastar, duplo clique, copiar e a seleção que sobrevive à reconstrução.
use super::SelectableText;
use crate::anim::Animator;
use crate::components::form::test_util::{key, paint, with_cx};
use crate::components::Component;
use crate::layout::FakeMeasurer;
use crate::prelude::*;
use crate::text_input::Clipboard;
use crate::{point, size, Modifiers, MouseButton, TextStyle, Tree};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Default)]
struct Mem(Rc<RefCell<Option<String>>>);

impl Clipboard for Mem {
    fn set_text(&mut self, t: &str) {
        *self.0.borrow_mut() = Some(t.into());
    }
    fn get_text(&mut self) -> Option<String> {
        self.0.borrow().clone()
    }
}

fn frame(t: &mut Tree<()>, s: &str) {
    let e = with_cx(&mut Animator::default(), |cx| {
        div().flex_col().items_start().child(SelectableText::new("txt", s.to_owned()).render(cx)).child(div().track_focus("botao").size(20.0))
    });
    t.rebuild(e, &TextStyle::default(), size(400.0, 200.0), &mut FakeMeasurer);
}

/// Meio do caractere `i` (o medidor falso dá uma largura fixa por caractere).
fn at(t: &Tree<()>, i: usize) -> crate::Point {
    let r = t.rect(t.find("txt").unwrap());
    let cw = TextStyle::default().size / 2.0;
    point(r.origin.x + cw * i as f32 + 1.0, r.origin.y + 4.0)
}

fn drag(t: &mut Tree<()>, a: usize, b: usize) {
    let (a, b, m) = (at(t, a), at(t, b), Modifiers::default());
    t.mouse_down(a, MouseButton::Left, m, &mut (), &mut EventCx::default());
    t.pointer_move(b, m, &mut (), &mut EventCx::default());
    t.mouse_up(b, MouseButton::Left, m, &mut (), &mut EventCx::default());
}

fn copied(t: &mut Tree<()>) -> Option<String> {
    let mem = Mem::default();
    let services = crate::cx::services::Services::new(FakeMeasurer, "Inter").with_clipboard(mem.clone());
    let _g = crate::cx::services::install(Rc::new(services));
    t.key_down(&KeyEvent::new(Key::Char('c'), Modifiers::platform_command()), &mut (), &mut EventCx::default());
    mem.0.take()
}

#[test]
fn drag_selects_and_copy_survives_rebuilds() {
    let mut t = Tree::new();
    frame(&mut t, "falha ao abrir");
    drag(&mut t, 0, 5);
    frame(&mut t, "falha ao abrir");
    assert_eq!(copied(&mut t).as_deref(), Some("falha"));
    frame(&mut t, "falha ao abrir o arquivo");
    assert_eq!(copied(&mut t).as_deref(), Some("falha"), "o texto cresceu no fim: a seleção fica");
    frame(&mut t, "outra coisa");
    assert_eq!(copied(&mut t), None, "o trecho mudou: a seleção cai");
}

#[test]
fn double_click_takes_the_word_and_select_all_takes_everything() {
    let mut t = Tree::new();
    frame(&mut t, "falha ao abrir");
    drag(&mut t, 7, 7);
    drag(&mut t, 7, 7);
    assert_eq!(copied(&mut t).as_deref(), Some("ao"));
    t.key_down(&KeyEvent::new(Key::Char('a'), Modifiers::platform_command()), &mut (), &mut EventCx::default());
    assert_eq!(copied(&mut t).as_deref(), Some("falha ao abrir"));
}

#[test]
fn drags_after_a_rebuild_in_the_middle_keep_extending() {
    let mut t = Tree::new();
    frame(&mut t, "falha ao abrir");
    let m = Modifiers::default();
    let (a, b) = (at(&t, 0), at(&t, 8));
    t.mouse_down(a, MouseButton::Left, m, &mut (), &mut EventCx::default());
    frame(&mut t, "falha ao abrir");
    t.pointer_move(b, m, &mut (), &mut EventCx::default());
    assert_eq!(copied(&mut t).as_deref(), Some("falha ao"));
}

#[test]
fn looks_like_text_no_caret_no_tab_stop_no_frames_at_rest() {
    let mut t = Tree::new();
    frame(&mut t, "oi");
    let w = t.rect(t.find("txt").unwrap()).size.width;
    assert!(w < 40.0, "largura do texto, não do pai: {w}");
    drag(&mut t, 1, 1);
    assert!(t.is_focused("txt"));
    assert_eq!(t.next_blink(std::time::Instant::now()), None, "sem cursor piscando");
    assert!(paint(&t).quads.is_empty(), "nem desenhado");
    assert!(!t.key_down(&key(Key::Down), &mut (), &mut EventCx::default()), "seta segue para quem rola");
    t.focus_next(false);
    t.focus_next(false);
    assert!(t.is_focused("botao"), "Tab pula o texto");
    drag(&mut t, 0, 2);
    frame(&mut t, "oi");
    assert_eq!(paint(&t).quads.len(), 1, "seleção pintada");
    t.focus("botao");
    assert!(paint(&t).quads.is_empty(), "sem foco a seleção some");
}
