//! Quebra de linha no CodeEditor: altura, teclas, mouse, gutter e rolagem.
use super::CodeEditor;
use crate::code::CodeEditorState;
use crate::components::basic::Component;
use crate::components::form::test_util::paint;
use crate::prelude::*;
use crate::testing::Headless;
use crate::{code_view, point, Modifiers, MouseButton};

struct V {
    s: CodeEditorState,
    wrap: bool,
    /// Colunas de texto do editor.
    cols: usize,
    /// Altura fixa; `None` = a do texto.
    height: Option<f32>,
    smooth: bool,
}

/// Célula do medidor de teste a 10 px; a linha tem 15.
const CELL: f32 = 6.0;
const LINE: f32 = 15.0;

fn lens(v: &mut V) -> &mut CodeEditorState {
    &mut v.s
}

fn app() -> Headless<V> {
    Headless::with_render(900.0, 600.0, |v: &mut V, cx| {
        // Gutter: 3 dígitos + 2 células.
        let w = (v.cols + 5) as f32 * CELL + 1.0;
        let e = match v.height {
            Some(h) => CodeEditor::new("ed", &v.s, lens).wrap(v.wrap).smooth(v.smooth).bordered(false).padding(0.0).font_size(10.0).render(cx).h(h),
            // O componente ocupa o pai; quem cresce com o texto é o elemento.
            None => code_view("ed", &v.s, lens).wrap_lines(v.wrap).code_padding(0.0).text_size(10.0),
        };
        div().size_full().items_start().child(e.w(w))
    })
}

fn view(text: &str, cols: usize, height: Option<f32>) -> V {
    V { s: CodeEditorState::with_text(text), wrap: true, cols, height, smooth: false }
}

fn focused(v: &mut V) -> Headless<V> {
    let mut app = app();
    app.update(v, |_, cx| cx.focus("ed"));
    app
}

fn height(app: &Headless<V>) -> f32 {
    app.tree.rect(app.tree.find("ed").unwrap()).size.height
}

#[test]
fn altura_natural_conta_as_linhas_de_tela() {
    let mut v = view("um dois tres quatro\nfim", 9, None);
    let mut app = app();
    app.settle(&mut v);
    // "um dois ", "tres ", "quatro", "fim".
    assert_eq!(height(&app), 4.0 * LINE);
    v.cols = 30;
    app.update(&mut v, |_, cx| cx.notify());
    assert_eq!(height(&app), 2.0 * LINE);
    v.wrap = false;
    v.cols = 9;
    app.update(&mut v, |_, cx| cx.notify());
    assert_eq!(height(&app), 2.0 * LINE, "sem quebra é uma linha por linha");
}

#[test]
fn pinta_os_pedacos_e_numera_so_o_primeiro() {
    let mut v = view("um dois tres quatro\nfim", 9, Some(8.0 * LINE));
    let mut app = app();
    app.settle(&mut v);
    let t = paint(&app.tree).texts;
    for s in ["um dois ", "tres ", "quatro", "fim", "1", "2"] {
        assert!(t.iter().any(|x| x == s), "{s:?} em {t:?}");
    }
    assert!(!t.iter().any(|x| x == "3"), "{t:?}");
}

#[test]
fn setas_home_e_end_andam_pelas_linhas_de_tela() {
    let mut v = view("um dois tres quatro\nfim", 9, Some(8.0 * LINE));
    let mut app = focused(&mut v);
    v.s.set_caret(3, false);
    app.press(&mut v, "down");
    assert_eq!(v.s.caret(), "um dois tre".len());
    app.press(&mut v, "down");
    assert_eq!(v.s.caret(), "um dois tres qua".len());
    app.press(&mut v, "down");
    assert_eq!(v.s.caret(), v.s.text().len());
    app.press(&mut v, "up");
    app.press(&mut v, "up");
    assert_eq!(v.s.caret(), "um dois tre".len(), "coluna lembrada");
    app.press(&mut v, "home");
    assert_eq!(v.s.caret(), "um dois ".len());
    app.press(&mut v, "end");
    assert_eq!(v.s.caret(), "um dois tres".len(), "antes do espaço da quebra");
    app.press(&mut v, "end");
    assert_eq!(v.s.caret(), "um dois tres quatro".len());
    app.press(&mut v, "home");
    app.press(&mut v, "home");
    assert_eq!(v.s.caret(), 0);
}

#[test]
fn clique_e_selecao_caem_no_pedaco_certo() {
    let mut v = view("um dois tres quatro\nfim", 9, Some(8.0 * LINE));
    let mut app = focused(&mut v);
    let r = app.tree.rect(app.tree.find("ed").unwrap());
    let at = |col: f32, row: f32| point(r.origin.x + (5.0 + col) * CELL, r.origin.y + (row + 0.5) * LINE);
    let m = Modifiers::default();
    app.dispatch(&mut v, |t, v, cx| t.mouse_down(at(2.0, 2.0), MouseButton::Left, m, v, cx));
    assert_eq!(v.s.caret(), "um dois tres qu".len());
    // Depois do fim de um pedaço o cursor fica nele, não no começo do seguinte.
    app.dispatch(&mut v, |t, v, cx| t.mouse_up(at(2.0, 2.0), MouseButton::Left, m, v, cx));
    app.dispatch(&mut v, |t, v, cx| t.mouse_down(at(8.9, 1.0), MouseButton::Left, m, v, cx));
    assert_eq!(v.s.caret(), "um dois tres".len());
}

#[test]
fn nada_rola_para_o_lado_e_o_cursor_fica_a_vista() {
    let long = "palavra ".repeat(200);
    let mut v = view(&long, 20, Some(6.0 * LINE));
    let mut app = focused(&mut v);
    app.press(&mut v, "cmd-end");
    let caret = app.tree.text_char_rect("ed".into(), v.s.caret()).unwrap();
    let r = app.tree.rect(app.tree.find("ed").unwrap());
    assert!(r.contains(caret.origin), "{caret:?} em {r:?}");
    let i = app.tree.find("ed").unwrap();
    let crate::tree::node::NodeKind::Code(c) = &app.tree.nodes[i].kind else { unreachable!() };
    assert_eq!((c.scroll.0, c.max.0), (0.0, 0.0));
    assert!(c.max.1 > 50.0 * LINE);
}

#[test]
fn mudar_a_largura_mantem_o_texto_do_topo() {
    let text: String = (0..200).map(|i| format!("linha{i} com varias palavras para quebrar\n")).collect();
    let mut v = view(&text, 20, Some(10.0 * LINE));
    v.smooth = true;
    let mut app = focused(&mut v);
    let r = app.tree.rect(app.tree.find("ed").unwrap());
    let p = point(r.origin.x + 60.0, r.origin.y + 20.0);
    app.dispatch(&mut v, |t, v, cx| {
        t.pointer_move(p, Modifiers::default(), v, cx);
        t.scroll_by(0.0, -60.0, false)
    });
    let top = |app: &Headless<V>| {
        let i = app.tree.find("ed").unwrap();
        let crate::tree::node::NodeKind::Code(c) = &app.tree.nodes[i].kind else { unreachable!() };
        c.rows().line_of((c.scroll.1 / c.line_h) as usize)
    };
    let before = top(&app);
    assert!(before > 20);
    for cols in [60, 12, 35] {
        v.cols = cols;
        app.update(&mut v, |_, cx| cx.notify());
        assert_eq!(top(&app), before, "com {cols} colunas");
    }
    v.wrap = false;
    app.update(&mut v, |_, cx| cx.notify());
    assert_eq!(top(&app), before);
}

#[test]
fn cursor_suave_ja_nasce_na_linha_de_tela_certa() {
    let mut v = view("um dois tres quatro\nfim", 9, Some(8.0 * LINE));
    v.smooth = true;
    v.s.set_caret("um dois tres qua".len(), false);
    let mut app = app();
    // O render ainda não sabe a largura: a quebra só existe depois do layout.
    app.tree.focus("ed");
    app.settle(&mut v);
    let want = app.tree.text_char_rect("ed".into(), v.s.caret()).unwrap();
    let caret = |app: &Headless<V>| paint(&app.tree).quads.iter().any(|(r, _)| r.size.width <= 2.0 && (r.origin.x - want.origin.x).abs() < 2.0 && want.contains(point(want.origin.x + 1.0, r.origin.y + r.size.height / 2.0)));
    assert!(caret(&app), "{want:?}: {:?}", paint(&app.tree).quads);
}
