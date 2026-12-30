//! CodeEditor de ponta a ponta sem janela: lista (reabrir, foco, snippet, rolagem), busca com
//! Shift+Enter e arraste com o mouse parado fora do editor.
use super::CodeEditor;
use crate::code::{CodeEditorState, Completion, CompletionItem, CompletionKind, Language, Snippet};
use crate::components::basic::Component;
use crate::prelude::*;
use crate::testing::Headless;
use crate::{point, ElementId, Modifiers, MouseButton, Point};
use std::time::Duration;

#[derive(Default)]
struct V {
    s: CodeEditorState,
    other: crate::TextInputState,
    accepted: Vec<String>,
}

fn app() -> Headless<V> {
    Headless::with_render(400.0, 400.0, |v: &mut V, cx| {
        let e = CodeEditor::new("ed", &v.s, |v: &mut V| &mut v.s)
            .completion(|_, req| {
                let items = ["select", "selecao", "from"].map(|w| CompletionItem::new(w, CompletionKind::Keyword)).to_vec();
                (!req.prefix().is_empty()).then(|| Completion::new(items))
            })
            .on_accept(|v, i, _| v.accepted.push(i.label.clone()))
            .render(cx)
            .h(150.0);
        let other = text_field("outro", &v.other, |v: &mut V| &mut v.other).w(100.0).h(20.0);
        div().size_full().flex_col().child(e).child(other)
    })
}

fn sql(text: &str) -> V {
    let mut s = CodeEditorState::with_text(text).language(Language::sql());
    s.move_doc_end(false);
    V { s, ..V::default() }
}

fn focused(text: &str) -> (Headless<V>, V) {
    let (mut app, mut v) = (app(), sql(text));
    app.update(&mut v, |_, cx| cx.focus("ed"));
    (app, v)
}

fn list_id() -> ElementId {
    ElementId::from(("code-completion", ElementId::from("ed").0 as usize))
}

#[test]
fn backspace_e_colar_reabrem_a_lista() {
    let (mut app, mut v) = focused("select");
    app.press(&mut v, "backspace");
    assert!(v.s.completion_open(), "apagar dentro da palavra mostra a lista");
    app.press(&mut v, "escape");
    app.press(&mut v, "delete");
    assert!(!v.s.completion_open(), "Delete não é digitar a palavra");
    app.press(&mut v, "cmd-z");
    assert!(!v.s.completion_open(), "desfazer também não");
    app.press(&mut v, "cmd-a");
    app.update(&mut v, |_, cx| cx.clipboard_set_text("sel"));
    app.press(&mut v, "cmd-v");
    assert!(v.s.completion_open());
    app.press(&mut v, "cmd-a");
    app.press(&mut v, "backspace");
    assert!(!v.s.completion_open(), "sem palavra antes do cursor não há o que completar");
}

#[test]
fn perder_o_foco_fecha_a_lista_e_clicar_nela_nao() {
    let (mut app, mut v) = focused("");
    app.type_text(&mut v, "se");
    assert!(v.s.completion_open());
    // Botão desce no segundo item: o editor continua com o foco e a lista, aberta.
    let r = app.tree.rect(app.tree.find(list_id()).expect("lista"));
    let p = point(r.origin.x + 40.0, r.origin.y + super::popup::ROW_H * 1.5);
    app.dispatch(&mut v, |t, v, cx| t.mouse_down(p, MouseButton::Left, Modifiers::default(), v, cx));
    assert!(app.tree.is_focused("ed") && v.s.completion_open());
    app.dispatch(&mut v, |t, v, cx| t.mouse_up(p, MouseButton::Left, Modifiers::default(), v, cx));
    assert_eq!((v.s.text(), v.accepted.len()), ("selecao", 1));
    app.type_text(&mut v, " fr");
    assert!(v.s.completion_open());
    app.click(&mut v, "outro");
    assert!(!v.s.completion_open());
    app.update(&mut v, |_, cx| cx.focus("ed"));
    assert!(app.tree.find(list_id()).is_none(), "voltar o foco não a ressuscita");
}

#[test]
fn tab_no_snippet_vai_para_a_parada_e_enter_aceita() {
    let (mut app, mut v) = focused("");
    v.s.insert_snippet(0..0, &Snippet::new("a, b").stop(0..1).stop(3..4));
    app.update(&mut v, |_, cx| cx.notify());
    app.type_text(&mut v, "se");
    assert!(v.s.completion_open() && v.s.in_snippet());
    app.press(&mut v, "tab");
    assert_eq!((v.s.text(), v.s.selected_text(), v.s.completion_open()), ("se, b", "b", false));
    app.type_text(&mut v, "fr");
    app.press(&mut v, "tab");
    assert_eq!(v.s.text(), "se, from", "fora do snippet Tab aceita");
}

#[test]
fn lista_fica_junto_do_cursor_com_o_editor_rolado() {
    let (mut app, mut v) = focused(&"select 1\n".repeat(100));
    app.type_text(&mut v, "se");
    app.settle(&mut v);
    let editor = app.tree.rect(app.tree.find("ed").unwrap());
    let list = app.tree.rect(app.tree.find(list_id()).unwrap());
    let caret = app.tree.text_char_rect("ed".into(), v.s.caret()).unwrap();
    assert!(editor.contains(point(caret.origin.x, caret.origin.y)), "o cursor está à vista: {caret:?}");
    assert!((list.origin.y - caret.bottom()).abs() < 12.0 || (caret.origin.y - list.bottom()).abs() < 40.0, "{list:?} longe de {caret:?}");
}

#[test]
fn shift_enter_na_busca_vai_para_a_anterior() {
    let (mut app, mut v) = focused("a b a b a");
    v.s.move_doc_start(false);
    v.s.open_find(false);
    app.update(&mut v, |_, cx| cx.focus(CodeEditor::find_id("ed")));
    app.type_text(&mut v, "a");
    let at = |v: &V| v.s.find().current();
    let first = at(&v);
    app.press(&mut v, "enter");
    assert_ne!(at(&v), first);
    app.press(&mut v, "shift-enter");
    assert_eq!(at(&v), first);
}

#[test]
fn arraste_parado_fora_continua_rolando() {
    let (mut app, mut v) = focused(&"linha\n".repeat(200));
    v.s.move_doc_start(false);
    app.update(&mut v, |_, cx| cx.notify());
    let r = app.tree.rect(app.tree.find("ed").unwrap());
    let m = Modifiers::default();
    let start = point(r.origin.x + 60.0, r.origin.y + 20.0);
    let out = point(start.x, r.bottom() + 15.0);
    app.dispatch(&mut v, |t, v, cx| t.mouse_down(start, MouseButton::Left, m, v, cx));
    let mv = |app: &mut Headless<V>, v: &mut V, p: Point| app.dispatch(v, |t, v, cx| t.pointer_move(p, m, v, cx));
    mv(&mut app, &mut v, out);
    let line = |v: &V| v.s.line_col(v.s.caret()).0;
    let l0 = line(&v);
    app.advance(&mut v, Duration::from_millis(500));
    let l1 = line(&v);
    assert!(l1 > l0 + 5, "{l0} -> {l1}");
    // De volta para dentro, para; soltar o botão fora, também.
    mv(&mut app, &mut v, start);
    let l = line(&v);
    app.advance(&mut v, Duration::from_millis(500));
    assert_eq!(line(&v), l);
    mv(&mut app, &mut v, out);
    app.dispatch(&mut v, |t, v, cx| t.mouse_up(out, MouseButton::Left, m, v, cx));
    let l = line(&v);
    app.advance(&mut v, Duration::from_millis(500));
    assert_eq!(line(&v), l);
}
