//! Documento, edição, atalhos de markdown, conversões e layout com quebra.
use super::doc::Doc;
use super::layout::{layout_flow, wrap, FlowSettings};
use super::*;
use crate::input::{Key, KeyEvent};
use crate::layout::{FakeMeasurer, MeasureCache};
use crate::style::TextStyle;
use crate::text_input::Clipboard;
use crate::Modifiers;

#[derive(Default)]
struct Clip(Option<String>);

impl Clipboard for Clip {
    fn set_text(&mut self, t: &str) {
        self.0 = Some(t.to_owned());
    }
    fn get_text(&mut self) -> Option<String> {
        self.0.clone()
    }
}

fn typed(s: &mut RichTextState, text: &str, rich: bool) {
    for c in text.chars() {
        if c == '\n' {
            s.newline(rich);
        } else {
            s.type_char(c, rich);
        }
    }
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(Key::Char(c), Modifiers { ctrl: true, ..Modifiers::default() })
}

#[test]
fn replace_keeps_runs_and_blocks_consistent() {
    let mut d = Doc::plain("ab\ncd\nef");
    d.set_block(1, Block::new(BlockKind::Bullet));
    d.set_attrs(1..5, |a| a.bold = true);
    // Apaga do meio do 1º ao meio do 2º parágrafo: sobra o bloco do 1º.
    d.replace(1..4, "X\nY", &Attrs::default());
    assert_eq!(d.text, "aX\nYd\nef");
    assert_eq!(d.blocks.len(), 3);
    assert_eq!(d.blocks[1].kind, BlockKind::Paragraph, "novo parágrafo herda o bloco do primeiro");
    let total: usize = d.runs.iter().map(|r| r.len).sum();
    assert_eq!(total, d.text.len());
    assert!(d.all(4..5, |a| a.bold), "o 'd' que sobrou continua negrito");
}

#[test]
fn typing_inherits_style_and_pending_mark() {
    let mut s = RichTextState::new();
    s.toggle_mark(Mark::Bold);
    typed(&mut s, "oi", true);
    assert!(s.doc.all(0..2, |a| a.bold));
    s.toggle_mark(Mark::Bold);
    typed(&mut s, " tu", true);
    assert!(!s.doc.all(2..5, |a| a.bold));
    // Seleção inteira negrita: alterna desliga.
    s.set_selection(0..2);
    assert!(s.mark_active(Mark::Bold));
    s.toggle_mark(Mark::Bold);
    assert!(!s.mark_active(Mark::Bold));
    assert!(s.undo());
    assert!(s.doc.all(0..2, |a| a.bold));
}

#[test]
fn markdown_shortcuts_make_blocks_and_marks() {
    let mut s = RichTextState::new();
    typed(&mut s, "# Título", true);
    assert_eq!(s.text(), "Título");
    assert_eq!(s.block().kind, BlockKind::Heading(1));
    // Enter depois de título volta a parágrafo.
    typed(&mut s, "\n- um\ndois\n\nfim **forte** e *leve*", true);
    assert_eq!(s.block_at(1).unwrap().kind, BlockKind::Bullet);
    assert_eq!(s.block_at(2).unwrap().kind, BlockKind::Bullet);
    // Enter em item vazio sai da lista.
    assert_eq!(s.block_at(3).unwrap().kind, BlockKind::Paragraph);
    let t = s.text().to_owned();
    assert!(t.ends_with("fim forte e leve"), "{t:?}");
    let f = t.find("forte").unwrap();
    assert!(s.doc.all(f..f + 5, |a| a.bold));
    let l = t.find("leve").unwrap();
    assert!(s.doc.all(l..l + 4, |a| a.italic));
    // Depois da marca fechada a digitação volta ao normal.
    typed(&mut s, "!", true);
    assert!(!s.doc.all(s.text().len() - 1..s.text().len(), |a| a.italic));
}

#[test]
fn text_area_mode_ignores_markdown() {
    let mut s = TextAreaState::new();
    typed(&mut s, "# não\n**cru**", false);
    assert_eq!(s.text(), "# não\n**cru**");
    assert_eq!(s.block().kind, BlockKind::Paragraph);
}

#[test]
fn backspace_at_list_start_removes_block_then_joins() {
    let mut s = RichTextState::from_markdown("a\n\n- b");
    s.set_caret(s.para_range(1).start, false);
    assert!(s.backspace(false, true));
    assert_eq!(s.block_at(1).unwrap().kind, BlockKind::Paragraph);
    assert_eq!(s.text(), "a\nb");
    s.backspace(false, true);
    assert_eq!(s.text(), "ab");
}

#[test]
fn tab_indents_lists_and_numbers_restart() {
    let mut s = RichTextState::from_markdown("1. a\n2. b\n3. c");
    s.set_caret(s.para_range(1).start, false);
    assert!(s.tab(false, true));
    assert_eq!(s.block_at(1).unwrap().indent, 1);
    let md = s.to_markdown();
    assert_eq!(md, "1. a\n  1. b\n2. c");
}

#[test]
fn markdown_round_trip() {
    let md = "# Título\n\nTexto com **negrito**, *itálico*, ~~risco~~, `code` e [link](https://x.dev).\n\n- um\n  - dois\n- [x] feito\n- [ ] falta\n\n> citação\n\n```\nlet x = 1;\n\nfn f() {}\n```";
    let s = RichTextState::from_markdown(md);
    assert_eq!(s.block_at(0).unwrap().kind, BlockKind::Heading(1));
    assert_eq!(s.to_markdown(), md);
    let html = s.to_html();
    assert!(html.contains("<h1>Título</h1>"), "{html}");
    assert!(html.contains("<strong>negrito</strong>"));
    assert!(html.contains("<a href=\"https://x.dev\">link</a>"));
    assert!(html.contains("<pre><code>let x = 1;\n\nfn f() {}</code></pre>"), "{html}");
    assert!(html.contains("checked"));
}

#[test]
fn links_insert_edit_and_stop_extending() {
    let mut s = RichTextState::from_markdown("veja aqui");
    s.set_selection(5..9);
    s.open_link_editor();
    s.link_input.set_text("https://a.b");
    assert!(s.apply_link_editor());
    assert_eq!(s.link_at(6).map(|(r, u)| (r, u.to_string())), Some((5..9, "https://a.b".into())));
    // Digitar no fim do link não o estende.
    s.set_caret(9, false);
    typed(&mut s, "!", true);
    assert!(s.link_at(9).is_some_and(|(r, _)| r == (5..9)));
    assert_eq!(s.to_markdown(), "veja [aqui](https://a.b)!");
}

#[test]
fn ctrl_keys_format_and_copy_paste_keeps_style() {
    let mut s = RichTextState::from_markdown("abc def");
    let mut clip = Clip::default();
    s.set_selection(0..3);
    s.handle_key(&ctrl('b'), &mut clip, true);
    assert!(s.doc.all(0..3, |a| a.bold));
    s.handle_key(&ctrl('c'), &mut clip, true);
    s.set_caret(s.text().len(), false);
    s.handle_key(&ctrl('v'), &mut clip, true);
    assert_eq!(s.text(), "abc defabc");
    assert!(s.doc.all(7..10, |a| a.bold), "colou com o negrito");
    // Na text area o mesmo atalho não formata.
    let mut p = TextAreaState::with_text("abc");
    p.select_all();
    assert!(!p.handle_key(&ctrl('b'), &mut clip, false).handled());
}

#[test]
fn max_chars_cuts_insertions() {
    let mut s = TextAreaState::new().max_chars(Some(5));
    typed(&mut s, "abcdefg", false);
    assert_eq!(s.text(), "abcde");
    s.select_all();
    assert!(s.insert("xy"));
    assert_eq!(s.text(), "xy");
}

#[test]
fn wrap_breaks_after_spaces_and_inside_long_words() {
    let chars: Vec<char> = "aa bb cccccccc".chars().collect();
    let xs: Vec<f32> = (0..=chars.len()).map(|i| i as f32 * 10.0).collect();
    assert_eq!(wrap(&chars, &xs, 55.0), vec![0, 6, 11]);
}

fn layout_of(s: &RichTextState, width: f32, rich: bool) -> FlowLayout {
    let mut cache = MeasureCache::default();
    let st = FlowSettings { rich, ..FlowSettings::default() };
    layout_flow(&mut cache, &mut FakeMeasurer, &s.doc, width, &TextStyle::default(), &st)
}

#[test]
fn layout_wraps_and_moves_by_visual_lines() {
    // Medidor falso: 7 px por caractere (14/2).
    let mut s = TextAreaState::with_text("uma frase longa que quebra\nfim");
    let l = std::rc::Rc::new(layout_of(&s, 70.0, false));
    assert!(l.paras[0].layout.lines.len() >= 3, "{:?}", l.paras[0].layout.lines.iter().map(|x| x.range.clone()).collect::<Vec<_>>());
    s.view.borrow_mut().layout = Some(l.clone());
    s.set_caret(1, false);
    s.move_lines(1, false);
    let second = l.paras[0].layout.lines[1].range.clone();
    assert!(second.contains(&s.caret()), "{} em {second:?}", s.caret());
    // End para antes do espaço da quebra; Home volta ao começo da linha visual.
    s.move_end(false);
    assert_eq!(&s.text()[s.caret()..s.caret() + 1], " ");
    s.move_home(false);
    assert_eq!(s.caret(), second.start);
    // Clique abaixo do texto vai para o fim.
    assert_eq!(l.index_at(s.text(), 0.0, 9999.0), s.text().len());
}

#[test]
fn layout_cache_reuses_untouched_paragraphs() {
    let mut s = RichTextState::from_markdown("um\n\ndois\n\ntrês");
    let mut cache = MeasureCache::default();
    let st = FlowSettings { rich: true, ..FlowSettings::default() };
    let a = layout_flow(&mut cache, &mut FakeMeasurer, &s.doc, 200.0, &TextStyle::default(), &st);
    s.set_caret(s.text().len(), false);
    typed(&mut s, "!", true);
    let b = layout_flow(&mut cache, &mut FakeMeasurer, &s.doc, 200.0, &TextStyle::default(), &st);
    assert!(std::rc::Rc::ptr_eq(&a.paras[0].layout, &b.paras[0].layout));
    assert!(!std::rc::Rc::ptr_eq(&a.paras[2].layout, &b.paras[2].layout));
}

#[test]
fn headings_are_taller_and_lists_get_markers() {
    let s = RichTextState::from_markdown("# T\n\n1. a\n2. b\n\n- c");
    let l = layout_of(&s, 300.0, true);
    assert!(l.paras[0].layout.lines[0].h > l.paras[1].layout.lines[0].h);
    let marks: Vec<_> = l.paras.iter().map(|p| p.marker.as_deref().map(str::to_owned)).collect();
    assert_eq!(marks, vec![None, Some("1.".into()), Some("2.".into()), Some("•".into())]);
}

#[test]
fn html_export_drops_unsafe_link_schemes() {
    let s = RichTextState::from_markdown("[a](javascript:alert(1)) [b](JaVa\tScript:x) [c](https://ok.dev) [d](/rel) [e](mailto:x@y.z)");
    let html = s.to_html();
    assert!(!html.to_ascii_lowercase().contains("script:"), "{html}");
    assert!(html.contains("href=\"https://ok.dev\""));
    assert!(html.contains("href=\"/rel\""));
    assert!(html.contains("href=\"mailto:x@y.z\""));
}
