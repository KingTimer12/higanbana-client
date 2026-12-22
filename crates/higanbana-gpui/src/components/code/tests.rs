//! CodeEditor na árvore sem GPU: pinta só o visível, clique vira byte, roda rola,
//! cursor fora da vista rola até ele, lista de autocompletar pelo teclado e Ctrl+F.
use super::CodeEditor;
use crate::anim::Animator;
use crate::code::{CodeEditorState, Completion, CompletionItem, CompletionKind, Diagnostic, Language};
use crate::components::basic::Component;
use crate::components::form::test_util::{build, key, paint, with_cx};
use crate::layout::FakeMeasurer;
use crate::prelude::*;
use crate::{point, size, Modifiers, MouseButton, TextStyle, Tree};

#[derive(Default)]
struct V {
    s: CodeEditorState,
    asked: Vec<String>,
    accepted: Vec<String>,
    changes: usize,
}

fn view(v: &V) -> Element<V> {
    let mut a = Animator::default();
    with_cx(&mut a, |cx| {
        let e = CodeEditor::new("ed", &v.s, |v: &mut V| &mut v.s)
            .diagnostics(vec![Diagnostic::error(0..1, "erro")])
            .completion(|v: &V, req| {
                let _ = &v.asked;
                let words = ["select", "sum()", "from"];
                let items = words
                    .iter()
                    .map(|w| if w.ends_with("()") { CompletionItem::new(*w, CompletionKind::Function).insert("sum(${1:x})") } else { CompletionItem::new(*w, CompletionKind::Keyword) })
                    .collect();
                (!req.prefix().is_empty()).then(|| Completion::new(items))
            })
            .on_accept(|v, item, _| v.accepted.push(item.label.clone()))
            .on_change(|v, _| v.changes += 1)
            .render(cx)
            .h(150.0);
        div().size_full().child(e)
    })
}

fn rebuild(t: &mut Tree<V>, v: &V) {
    t.rebuild(view(v), &TextStyle::default(), size(300.0, 200.0), &mut FakeMeasurer);
}

fn sql(text: &str) -> V {
    V { s: CodeEditorState::with_text(text).language(Language::sql()), ..V::default() }
}

fn lines(n: usize) -> String {
    (1..=n).map(|i| format!("select {i}")).collect::<Vec<_>>().join("\n")
}

#[test]
fn paints_tokens_and_line_numbers() {
    let v = sql("select 1\nfrom t");
    let r = paint(&build(view(&v)));
    for s in ["select", "1", "from", "t", "2"] {
        assert!(r.texts.iter().any(|x| x == s), "{s} em {:?}", r.texts);
    }
}

#[test]
fn only_visible_lines_are_painted() {
    let v = sql(&lines(500));
    let r = paint(&build(view(&v)));
    // 150 px de altura com linhas de 20 px: umas 8 linhas, nada perto da 500.
    assert!(r.texts.iter().any(|x| x == "5"));
    assert!(!r.texts.iter().any(|x| x == "500" || x == "40"), "{:?}", r.texts);
}

#[test]
fn click_maps_to_line_and_column() {
    let mut v = sql("select 1\nfrom t");
    let mut t = build(view(&v));
    // Medidor falso a 13 px: célula 6,5, linha 20, gutter 33; borda 1 + margem 8.
    let p = point(1.0 + 33.0 + 8.0 + 2.0 * 6.5 + 1.0, 1.0 + 8.0 + 20.0 + 5.0);
    t.mouse_down(p, MouseButton::Left, Modifiers::default(), &mut v, &mut EventCx::default());
    assert_eq!(v.s.caret(), "select 1\nfr".len());
    assert!(t.is_focused("ed"));
}

#[test]
fn wheel_scrolls_and_caret_moves_scroll_into_view() {
    let mut v = sql(&lines(100));
    let mut t = build(view(&v));
    t.mouse_move(point(100.0, 60.0));
    assert!(t.scroll_by(0.0, -1.0, false), "roda para baixo rola o editor");
    let r = paint(&t);
    assert!(!r.texts.iter().any(|x| x == "1"), "linha 1 saiu: {:?}", r.texts);
    // Ctrl+End leva o cursor ao fim; o editor rola até ele.
    t.focus("ed");
    t.key_down(&KeyEvent::new(Key::End, Modifiers::platform_command()), &mut v, &mut EventCx::default());
    rebuild(&mut t, &v);
    let r = paint(&t);
    assert!(r.texts.iter().any(|x| x == "100"), "{:?}", r.texts);
}

#[test]
fn typing_opens_completion_and_enter_inserts_snippet() {
    let mut v = sql("");
    let mut t = build(view(&v));
    t.focus("ed");
    for c in "su".chars() {
        t.char_input(c, &mut v, &mut EventCx::default());
    }
    assert!(v.s.completion_open());
    rebuild(&mut t, &v);
    let r = paint(&t);
    assert!(r.texts.iter().any(|x| x == "m()"), "resto do label depois do prefixo: {:?}", r.texts);
    // ↓ não move o cursor do texto: escolhe na lista.
    t.key_down(&key(Key::Down), &mut v, &mut EventCx::default());
    t.key_down(&key(Key::Up), &mut v, &mut EventCx::default());
    t.key_down(&key(Key::Enter), &mut v, &mut EventCx::default());
    assert_eq!(v.s.text(), "sum(x)");
    assert_eq!(v.s.selected_text(), "x");
    assert_eq!(v.accepted, ["sum()"]);
    assert!(v.changes >= 3);
    // Tab sai do snippet para depois do `)`.
    t.key_down(&key(Key::Tab), &mut v, &mut EventCx::default());
    assert_eq!(v.s.caret(), 6);
    assert!(!v.s.completion_open());
}

#[test]
fn escape_closes_the_list_and_space_closes_it_too() {
    let mut v = sql("");
    let mut t = build(view(&v));
    t.focus("ed");
    t.char_input('s', &mut v, &mut EventCx::default());
    assert!(v.s.completion_open());
    t.key_down(&key(Key::Escape), &mut v, &mut EventCx::default());
    assert!(!v.s.completion_open());
    t.char_input('e', &mut v, &mut EventCx::default());
    assert!(v.s.completion_open());
    t.char_input(' ', &mut v, &mut EventCx::default());
    assert!(!v.s.completion_open());
}

#[test]
fn ctrl_f_opens_the_find_bar_and_highlights_matches() {
    let mut v = sql("select a from a");
    let mut t = build(view(&v));
    t.focus("ed");
    v.s.set_selection(7..8);
    let ctrl = Modifiers::platform_command();
    t.key_down(&KeyEvent::new(Key::Char('f'), ctrl), &mut v, &mut EventCx::default());
    assert!(v.s.find().is_open());
    assert_eq!(v.s.find_matches().len(), 2);
    rebuild(&mut t, &v);
    let r = paint(&t);
    assert!(r.texts.iter().any(|x| x == "1 de 2"), "{:?}", r.texts);
}

fn view_fmt(v: &V) -> Element<V> {
    let mut a = Animator::default();
    with_cx(&mut a, |cx| {
        let e = CodeEditor::new("ed", &v.s, |v: &mut V| &mut v.s).formatter(|_, t| Some(t.to_uppercase())).render(cx).h(150.0);
        div().size_full().child(e)
    })
}

#[test]
fn ctrl_g_opens_goto_bar_and_enter_jumps() {
    let mut v = sql("a\nb\nc\nd");
    let mut t = build(view(&v));
    t.focus("ed");
    let ctrl = Modifiers::platform_command();
    t.key_down(&KeyEvent::new(Key::Char('g'), ctrl), &mut v, &mut EventCx::default());
    assert!(v.s.goto_open());
    rebuild(&mut t, &v);
    assert!(paint(&t).texts.iter().any(|x| x == "Ir para linha"));
    // O app aplicaria o `cx.focus` pedido; aqui foca à mão.
    t.focus(crate::element::ElementId::from(("code-goto", crate::element::ElementId::from("ed").0 as usize)));
    // A linha atual vem selecionada: digitar troca.
    t.char_input('3', &mut v, &mut EventCx::default());
    t.key_down(&key(Key::Enter), &mut v, &mut EventCx::default());
    assert!(!v.s.goto_open());
    assert_eq!(v.s.caret(), 4);
}

#[test]
fn shift_alt_f_formats_and_eats_the_option_char() {
    let mut v = sql("select 1");
    let mut t = build(view_fmt(&v));
    t.focus("ed");
    let m = Modifiers { shift: true, alt: true, ..Modifiers::default() };
    t.key_down(&KeyEvent::new(Key::Char('f'), m), &mut v, &mut EventCx::default());
    // O macOS manda `Ï` logo depois: não pode entrar no texto.
    t.char_input('Ï', &mut v, &mut EventCx::default());
    assert_eq!(v.s.text(), "SELECT 1");
    t.char_input('x', &mut v, &mut EventCx::default());
    assert_eq!(v.s.text(), "xSELECT 1", "só o caractere seguinte é engolido");
}

#[test]
fn ctrl_d_and_gutter_click() {
    let mut v = sql("select a\nfrom a");
    let mut t = build(view(&v));
    t.focus("ed");
    v.s.set_caret(7, false);
    let ctrl = Modifiers::platform_command();
    t.key_down(&KeyEvent::new(Key::Char('d'), ctrl), &mut v, &mut EventCx::default());
    assert_eq!(v.s.selection(), 7..8);
    t.key_down(&KeyEvent::new(Key::Char('d'), ctrl), &mut v, &mut EventCx::default());
    assert_eq!(v.s.selection(), 14..15);
    // Gutter: borda 1 + 10 px (dentro dos 33 do gutter), segunda linha.
    rebuild(&mut t, &v);
    t.mouse_down(point(11.0, 1.0 + 8.0 + 20.0 + 5.0), MouseButton::Left, Modifiers::default(), &mut v, &mut EventCx::default());
    assert_eq!(v.s.selection(), 9..15);
}

#[test]
fn provedor_com_a_view_mutavel_e_lista_refeita_quando_os_dados_chegam() {
    #[derive(Default)]
    struct App {
        s: CodeEditorState,
        catalog: Vec<&'static str>,
        asked: Vec<(usize, crate::code::CompletionTrigger)>,
        accepted: Option<u64>,
    }
    let mut a = Animator::default();
    let mut frame = |t: &mut Tree<App>, v: &App| {
        let mut tasks = Vec::new();
        let root = with_cx(&mut a, |cx| {
            let e = CodeEditor::new("ed", &v.s, |v: &mut App| &mut v.s)
                .completion_mut(|v, req| {
                    v.asked.push((req.cursor, req.trigger));
                    let items = v.catalog.iter().enumerate().map(|(i, l)| CompletionItem::new(*l, CompletionKind::Table).key(i as u64)).collect::<Vec<_>>();
                    Some(Completion { loading: items.is_empty(), ..Completion::new(items) })
                })
                .on_accept(|v, item, _| v.accepted = item.key)
                .render(cx);
            tasks.append(&mut cx.tasks);
            div().size_full().child(e)
        });
        t.rebuild(root, &TextStyle::default(), size(300.0, 200.0), &mut FakeMeasurer);
        tasks
    };
    let mut v = App::default();
    let mut t = Tree::new();
    assert!(frame(&mut t, &v).is_empty());
    t.focus("ed");
    t.char_input('p', &mut v, &mut EventCx::default());
    assert!(v.s.completion_loading());
    // O catálogo chega: o app só avisa.
    v.catalog = vec!["pagamentos", "pedidos"];
    assert!(v.s.refresh_completion());
    let mut tasks = crate::cx::Tasks::default();
    for req in frame(&mut t, &v) {
        tasks.submit(req, &crate::gfx::Waker::noop());
    }
    let cx = tasks.drain_blocking(&mut v, std::time::Duration::from_secs(5)).expect("consulta refeita");
    assert!(cx.is_notified());
    assert_eq!(v.asked, [(1, crate::code::CompletionTrigger::Typed('p')), (1, crate::code::CompletionTrigger::Refresh)]);
    assert_eq!(v.s.completion_items().count(), 2);
    assert!(frame(&mut t, &v).is_empty(), "não repete");
    t.key_down(&key(Key::Down), &mut v, &mut EventCx::default());
    t.key_down(&key(Key::Enter), &mut v, &mut EventCx::default());
    assert_eq!((v.s.text(), v.accepted), ("pedidos", Some(1)));
}

#[test]
fn preenche_o_pai_sem_altura_e_respeita_a_do_app() {
    let v = sql("select 1");
    let h = |f: fn(Element<V>) -> Element<V>| {
        let mut a = Animator::default();
        let root = with_cx(&mut a, |cx| {
            let e = CodeEditor::new("ed", &v.s, |v: &mut V| &mut v.s).render(cx).id("raiz");
            div().size_full().flex_col().child(div().h(40.0).flex_shrink_0()).child(f(e))
        });
        let t = build(root);
        t.rect(t.find("raiz").unwrap()).size.height
    };
    assert_eq!(h(|e| e), 160.0, "o que sobra dos 200");
    assert_eq!(h(|e| e.h(50.0)), 50.0);
    assert_eq!(h(|e| e.flex_1().min_h(0.0)), 160.0);
}

#[test]
fn cartao_do_mouse_mostra_problema_detalhe_e_dica() {
    let mut v = sql("select 1");
    let info = crate::code::HoverInfo { range: 0..6, title: "SELECT".into(), detail: "palavra-chave".into() };
    v.s.hover = crate::code::HoverCard::at(1, &[Diagnostic::error(0..6, "erro").detail("Sintaxe")], Some(info));
    let r = paint(&build(view(&v)));
    for s in ["erro", "Sintaxe", "SELECT", "palavra-chave"] {
        assert!(r.texts.iter().any(|x| x == s), "{s}: {:?}", r.texts);
    }
}

#[test]
fn busca_aberta_pelo_app_foca_pelo_id_publico() {
    let mut v = sql("select a from a");
    v.s.open_find(false);
    let mut t = build(view(&v));
    t.focus(CodeEditor::find_id("ed"));
    t.char_input('a', &mut v, &mut EventCx::default());
    assert_eq!(v.s.find().query.text(), "a");
    v.s.open_goto();
    let t = build(view(&v));
    assert!(t.find(CodeEditor::goto_id("ed")).is_some());
}

#[test]
fn textos_do_editor_seguem_o_idioma() {
    let mut v = sql("select a from a");
    v.s.set_selection(7..8);
    v.s.open_find(false);
    v.s.set_completion(Some(Completion::new(vec![CompletionItem::new("a", CompletionKind::Text)])));
    crate::labels::set(crate::labels::Labels::en());
    let r = paint(&build(view(&v)));
    crate::labels::set(crate::labels::Labels::pt());
    for s in ["1 of 2", "↵ insert   ↑↓ choose   esc close"] {
        assert!(r.texts.iter().any(|x| x == s), "{s}: {:?}", r.texts);
    }
}
