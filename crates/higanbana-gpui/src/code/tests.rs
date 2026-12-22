//! Editor sem GPU: edição, indentação, comentários, desfazer, busca, snippets e léxico.
use super::lines::{byte_at_col, col_of};
use super::*;
use crate::gfx::Modifiers;
use crate::input::{Key, KeyEvent};
use crate::text_input::{Clipboard, InputOutcome};

#[derive(Default)]
struct MemClip(Option<String>);

impl Clipboard for MemClip {
    fn set_text(&mut self, t: &str) {
        self.0 = Some(t.into());
    }
    fn get_text(&mut self) -> Option<String> {
        self.0.clone()
    }
}

fn key(k: Key) -> KeyEvent {
    KeyEvent::new(k, Modifiers::default())
}

fn mods(k: Key, ctrl: bool, shift: bool, alt: bool) -> KeyEvent {
    KeyEvent::new(k, Modifiers { ctrl, shift, alt, meta: ctrl && cfg!(target_os = "macos"), caps_lock: false })
}

fn press(s: &mut CodeEditorState, ev: KeyEvent) -> InputOutcome {
    s.handle_key(&ev, &mut MemClip::default(), 10)
}

fn typed(s: &mut CodeEditorState, text: &str) {
    for c in text.chars() {
        if c == '\n' {
            press(s, key(Key::Enter));
        } else {
            s.handle_char(c);
        }
    }
}

fn sql() -> CodeEditorState {
    CodeEditorState::new().language(Language::sql())
}

/// Texto com `|` marcando o cursor.
fn shown(s: &CodeEditorState) -> String {
    let mut t = s.text().to_owned();
    t.insert(s.caret(), '|');
    t
}

#[test]
fn columns_expand_tabs_and_wide_chars() {
    assert_eq!(col_of("\tab", 1, 4), 4);
    assert_eq!(col_of("a\tb", 2, 4), 4);
    assert_eq!(col_of("日本a", "日本".len(), 4), 4);
    assert_eq!(byte_at_col("\tab", 4.2, 4), 1);
    assert_eq!(byte_at_col("\tab", 1.0, 4), 0);
    assert_eq!(byte_at_col("日本", 1.2, 4), "日".len());
    assert_eq!(byte_at_col("ab", 99.0, 4), 2);
}

#[test]
fn pairs_close_skip_and_wrap() {
    let mut s = sql();
    typed(&mut s, "count(");
    assert_eq!(shown(&s), "count(|)");
    typed(&mut s, "x)");
    assert_eq!(shown(&s), "count(x)|");
    // Aspas não fecham grudadas numa palavra (`don't`).
    let mut s = sql();
    typed(&mut s, "don'");
    assert_eq!(shown(&s), "don'|");
    // Envolve a seleção.
    let mut s = sql().language(Language::sql());
    s.set_text("abc");
    s.select_all();
    s.handle_char('(');
    assert_eq!(s.text(), "(abc)");
    assert_eq!(s.selected_text(), "abc");
    // Backspace no par vazio apaga os dois.
    let mut s = sql();
    typed(&mut s, "(");
    press(&mut s, key(Key::Backspace));
    assert_eq!(shown(&s), "|");
}

#[test]
fn enter_keeps_and_opens_indentation() {
    let mut s = sql();
    typed(&mut s, "  select (");
    press(&mut s, key(Key::Enter));
    assert_eq!(shown(&s), "  select (\n      |\n  )");
    let mut s = sql();
    typed(&mut s, "    a\nb");
    assert_eq!(shown(&s), "    a\n    b|");
}

#[test]
fn tab_indents_blocks_and_backspace_eats_a_level() {
    let mut s = sql();
    s.set_text("a\nb\nc");
    s.set_selection(0..3);
    press(&mut s, key(Key::Tab));
    assert_eq!(s.text(), "    a\n    b\nc");
    assert_eq!(s.selected_text(), "a\n    b");
    press(&mut s, mods(Key::Tab, false, true, false));
    assert_eq!(s.text(), "a\nb\nc");
    let mut s = sql();
    typed(&mut s, "ab");
    s.set_caret(1, false);
    press(&mut s, key(Key::Tab));
    assert_eq!(shown(&s), "a   |b");
    let mut s = sql();
    press(&mut s, key(Key::Tab));
    press(&mut s, key(Key::Tab));
    press(&mut s, key(Key::Backspace));
    assert_eq!(shown(&s), "    |");
}

#[test]
fn ctrl_slash_toggles_line_comments() {
    let mut s = sql();
    s.set_text("  select 1\n    from t\n\n  where");
    s.set_selection(0..s.text().len());
    press(&mut s, mods(Key::Other(0xBF), true, false, false));
    assert_eq!(s.text(), "  -- select 1\n  --   from t\n\n  -- where");
    press(&mut s, mods(Key::Other(0xBF), true, false, false));
    assert_eq!(s.text(), "  select 1\n    from t\n\n  where");
    // Sem comentário de linha (texto puro), nada muda.
    let mut p = CodeEditorState::with_text("x");
    assert_eq!(press(&mut p, mods(Key::Other(0xBF), true, false, false)), InputOutcome::Moved);
}

#[test]
fn lines_move_duplicate_and_delete() {
    let mut s = sql();
    s.set_text("a\nb\nc");
    s.set_caret(2, false);
    press(&mut s, mods(Key::Up, false, false, true));
    assert_eq!(shown(&s), "|b\na\nc");
    press(&mut s, mods(Key::Down, false, false, true));
    press(&mut s, mods(Key::Down, false, false, true));
    assert_eq!(shown(&s), "a\nc\n|b");
    press(&mut s, mods(Key::Down, false, true, true));
    assert_eq!(shown(&s), "a\nc\nb\n|b");
    press(&mut s, mods(Key::Char('k'), true, true, false));
    assert_eq!(s.text(), "a\nc\nb");
}

#[test]
fn vertical_moves_remember_the_column() {
    let mut s = sql();
    s.set_text("abcdef\nab\nabcdef");
    s.set_caret(5, false);
    press(&mut s, key(Key::Down));
    assert_eq!(s.caret(), 9);
    press(&mut s, key(Key::Down));
    assert_eq!(s.caret(), 15);
    press(&mut s, key(Key::Down));
    assert_eq!(s.caret(), s.text().len());
    // Home alterna entre a indentação e a coluna 0.
    s.set_text("    x");
    s.set_caret(5, false);
    press(&mut s, key(Key::Home));
    assert_eq!(s.caret(), 4);
    press(&mut s, key(Key::Home));
    assert_eq!(s.caret(), 0);
}

#[test]
fn typing_undoes_by_word_and_redo_restores() {
    let mut s = sql();
    typed(&mut s, "select a");
    press(&mut s, key(Key::Enter));
    typed(&mut s, "from");
    assert_eq!(s.text(), "select a\nfrom");
    assert!(s.undo());
    assert_eq!(s.text(), "select a\n");
    assert!(s.undo());
    assert_eq!(s.text(), "select a");
    assert!(s.undo());
    assert_eq!(s.text(), "select");
    press(&mut s, mods(Key::Char('z'), true, true, false));
    assert_eq!(shown(&s), "select a|");
    press(&mut s, mods(Key::Char('y'), true, false, false));
    assert_eq!(s.text(), "select a\n");
    // Editar depois de desfazer descarta o refazer.
    s.undo();
    typed(&mut s, "!");
    assert!(!s.can_redo());
}

#[test]
fn find_is_case_and_word_aware_and_replace_all_is_one_undo() {
    assert_eq!(find_all("Ab ab aB", "ab", true, false), vec![3..5]);
    assert_eq!(find_all("Ab ab aB", "ab", false, false).len(), 3);
    assert_eq!(find_all("ab abc ab", "ab", false, true), vec![0..2, 7..9]);
    assert_eq!(find_all("Ação ação", "AÇÃO", false, false), vec![0..6, 7..13]);
    let mut s = sql();
    s.set_text("x = 1; y = x; x");
    s.find_mut().query.set_text("x");
    s.open_find(true);
    assert_eq!(s.find().current(), Some(0));
    s.find_step(1);
    assert_eq!(s.selection(), 11..12);
    s.find_mut().replacement.set_text("zz");
    assert_eq!(s.replace_all(), 3);
    assert_eq!(s.text(), "zz = 1; y = zz; zz");
    s.undo();
    assert_eq!(s.text(), "x = 1; y = x; x");
}

#[test]
fn completion_filters_ranks_and_inserts_snippets() {
    let mut s = sql();
    typed(&mut s, "SELECT rou");
    let items = vec![
        CompletionItem::new("count()", CompletionKind::Function).insert("count(${1:expr})"),
        CompletionItem::new("round()", CompletionKind::Function).insert("round(${1:number}, ${2:decimals})"),
        CompletionItem::new("ROUTINES", CompletionKind::Table),
    ];
    s.set_completion(Some(Completion::new(items)));
    let labels: Vec<&str> = s.completion_items().map(|(i, _, _)| i.label.as_str()).collect();
    assert_eq!(labels, ["round()", "ROUTINES"]);
    s.accept_completion();
    assert_eq!(s.text(), "SELECT round(number, decimals)");
    assert_eq!(s.selected_text(), "number");
    typed(&mut s, "price");
    assert!(s.in_snippet());
    s.next_snippet_stop();
    assert_eq!(s.selected_text(), "decimals");
    typed(&mut s, "2");
    s.next_snippet_stop();
    assert_eq!(shown(&s), "SELECT round(price, 2)|");
    assert!(!s.in_snippet());
}

#[test]
fn leaving_the_snippet_area_drops_it() {
    let mut s = sql();
    s.set_text("x ");
    s.set_caret(2, false);
    s.set_completion(Some(Completion::new(vec![CompletionItem::new("f", CompletionKind::Function).insert("f($1, $2)")])));
    s.accept_completion();
    assert!(s.in_snippet());
    s.set_caret(0, false);
    s.check_snippet();
    assert!(!s.in_snippet());
}

#[test]
fn sql_lexer_classifies_words_strings_and_comments() {
    let text = "SELECT count(*), 'it''s', \"Col\" FROM t -- fim\nWHERE a::int = $1 /* x */ AND b = 1.5e3";
    let mut toks = Vec::new();
    Language::sql().highlight(text, &mut toks);
    let kind_of = |frag: &str| {
        let at = text.find(frag).unwrap();
        toks.iter().find(|t| t.start as usize == at).map(|t| (t.kind, &text[t.start as usize..t.end as usize]))
    };
    assert_eq!(kind_of("SELECT"), Some((TokenKind::Keyword, "SELECT")));
    assert_eq!(kind_of("count"), Some((TokenKind::Function, "count")));
    assert_eq!(kind_of("'it"), Some((TokenKind::String, "'it''s'")));
    assert_eq!(kind_of("\"Col\""), Some((TokenKind::QuotedIdentifier, "\"Col\"")));
    assert_eq!(kind_of("-- fim"), Some((TokenKind::Comment, "-- fim")));
    assert_eq!(kind_of("int"), Some((TokenKind::Type, "int")));
    assert_eq!(kind_of("$1"), Some((TokenKind::Parameter, "$1")));
    assert_eq!(kind_of("/* x */"), Some((TokenKind::Comment, "/* x */")));
    assert_eq!(kind_of("1.5e3"), Some((TokenKind::Number, "1.5e3")));
    assert_eq!(kind_of("t "), Some((TokenKind::Identifier, "t")));
}

#[test]
fn snapshot_is_reused_until_the_text_changes() {
    let mut s = sql();
    s.set_text("select 1\nfrom t");
    let a = s.snapshot();
    assert!(std::rc::Rc::ptr_eq(&a, &s.snapshot()));
    assert_eq!(a.line_count(), 2);
    assert_eq!(a.line(1), "from t");
    assert_eq!(a.line_of(9), 1);
    typed(&mut s, "x");
    assert!(!std::rc::Rc::ptr_eq(&a, &s.snapshot()));
}

#[test]
fn read_only_navigates_but_never_edits() {
    let mut s = sql().read_only(true);
    s.set_text("abc");
    assert_eq!(s.handle_char('x'), InputOutcome::Ignored);
    assert_eq!(press(&mut s, key(Key::Backspace)), InputOutcome::Moved);
    press(&mut s, key(Key::End));
    assert_eq!(s.caret(), 3);
    assert_eq!(s.text(), "abc");
}

#[test]
fn pasted_crlf_becomes_lf() {
    let mut s = sql();
    let mut clip = MemClip(Some("a\r\nb".into()));
    s.paste(&mut clip);
    assert_eq!(s.text(), "a\nb");
    assert_eq!(s.line_col(s.caret()), (1, 1));
    assert_eq!(s.offset_of(1, 1), 3);
}

#[test]
fn occurrences_of_word_under_caret() {
    let mut s = CodeEditorState::with_text("id = id + idx; id").language(Language::sql());
    s.set_caret(1, false);
    let occ = s.word_occurrences();
    assert_eq!(&*occ, &[0..2, 5..7, 15..17], "palavra inteira: `idx` fica de fora");
    // Fora de palavra ou palavra única: nada.
    s.set_caret(3, false);
    assert!(s.word_occurrences().is_empty());
    s.set_caret(11, false);
    assert!(s.word_occurrences().is_empty(), "idx aparece uma vez");
    // Seleção de uma palavra também vale; seleção com espaço não.
    s.set_selection(5..7);
    assert_eq!(s.word_occurrences().len(), 3);
    s.set_selection(0..4);
    assert!(s.word_occurrences().is_empty());
}

#[test]
fn ctrl_d_selects_word_then_next_occurrence_wrapping() {
    let mut s = CodeEditorState::with_text("ab x ab y ab");
    s.set_caret(5, false);
    assert!(s.select_next_occurrence());
    assert_eq!(s.selection(), 5..7);
    assert!(s.select_next_occurrence());
    assert_eq!(s.selection(), 10..12);
    assert!(s.select_next_occurrence(), "dá a volta");
    assert_eq!(s.selection(), 0..2);
}

#[test]
fn go_to_line_and_column() {
    let mut s = CodeEditorState::with_text("um\ndois\ntres");
    assert!(s.go_to_str("2"));
    assert_eq!(s.caret(), 3);
    assert!(s.go_to_str(" 3:3 "));
    assert_eq!(s.caret(), "um\ndois\ntr".len());
    assert!(s.go_to_str("99,99"), "preso ao fim");
    assert_eq!(s.caret(), s.text().len());
    assert!(!s.go_to_str("abc"));
    assert!(!s.go_to_str("0"));
    s.open_goto();
    assert!(s.goto_open());
    s.goto_query_mut().set_text("1:2");
    assert!(s.submit_goto());
    assert!(!s.goto_open());
    assert_eq!(s.caret(), 1);
}

#[test]
fn format_replaces_all_in_one_undo_and_keeps_line_col() {
    let mut s = CodeEditorState::with_text("select a\nfrom t");
    s.set_caret("select a\nfr".len(), false);
    assert!(s.format_with(|t| Some(t.to_uppercase())));
    assert_eq!(s.text(), "SELECT A\nFROM T");
    assert_eq!(s.line_col(s.caret()), (1, 2));
    assert!(!s.format_with(|t| Some(t.to_owned())), "sem mudança");
    assert!(!s.format_with(|_| None));
    assert!(s.undo());
    assert_eq!(s.text(), "select a\nfrom t");
}

#[test]
fn gutter_click_and_drag_select_lines() {
    let mut s = CodeEditorState::with_text("a\nbb\nccc\nd");
    s.click_at(3, true, false);
    assert_eq!(s.selected_text(), "bb\n");
    assert!(s.drag_to(6));
    assert_eq!(s.selected_text(), "bb\nccc\n");
    assert!(s.drag_to(0), "arrastar para cima");
    assert_eq!(s.selection(), 0..5);
    assert_eq!(s.caret(), 0);
    // Clique no texto termina o modo linha.
    s.click_at(1, false, false);
    assert!(!s.drag_to(1));
    assert!(s.drag_to(3));
    assert_eq!(s.selection(), 1..3);
}

#[test]
fn font_zoom_is_clamped() {
    let mut s = CodeEditorState::new();
    assert_eq!(s.font_size(), None);
    s.zoom_by(13.0, 1.0);
    assert_eq!(s.font_size(), Some(14.0));
    for _ in 0..40 {
        s.zoom_by(13.0, 1.0);
    }
    assert_eq!(s.font_size(), Some(32.0));
    s.set_font_size(Some(1.0));
    assert_eq!(s.font_size(), Some(8.0));
}

/// Fichas de `text` sem pontuação nem operador.
fn read(lang: &Language, text: &str) -> Vec<(TokenKind, String)> {
    let mut toks = Vec::new();
    lang.highlight(text, &mut toks);
    toks.iter().filter(|t| !matches!(t.kind, TokenKind::Punctuation | TokenKind::Operator)).map(|t| (t.kind, text[t.start as usize..t.end as usize].to_owned())).collect()
}

#[test]
fn membro_depois_do_ponto_nao_e_palavra_chave() {
    let js = || Language::new("js").keywords(["new", "delete", "db"]).types(["Date"]).constants(["null"]);
    let text = "db.new x . Date y.delete(1) [...new Date] null";
    use TokenKind::*;
    let kinds = |l: &Language| read(l, text).into_iter().map(|(k, _)| k).collect::<Vec<_>>();
    assert_eq!(kinds(&js().plain_members(true)), [Keyword, Identifier, Identifier, Identifier, Identifier, Function, Number, Keyword, Type, Constant]);
    assert_eq!(kinds(&js())[1], Keyword, "padrão igual ao de antes");
}

#[test]
fn prefixo_marca_palavras_e_chaves_entre_aspas() {
    let l = Language::new("mongo").strings(['"']).prefixed('$', TokenKind::Parameter);
    use TokenKind::*;
    let got = read(&l, r#"{ $match: 1, "$sum" : "$total", "a": $ }"#);
    let got: Vec<_> = got.iter().map(|(k, s)| (*k, s.as_str())).collect();
    assert_eq!(got, [(Parameter, "$match"), (Number, "1"), (Parameter, "\"$sum\""), (String, "\"$total\""), (String, "\"a\""), (Identifier, "$")]);
    assert!(l.word_char('$'), "duplo clique e autocompletar pegam o prefixo");
    assert!(!Language::new("x").word_char('$'));
}

#[test]
fn snippet_por_intervalos_nao_escapa_nada() {
    let mut s = sql();
    typed(&mut s, "x me");
    let snip = Snippet::new("{ $match: { ação: 1 } }").stop(12..18).stop(2..8).stop(100..200);
    s.set_completion(Some(Completion::new(vec![CompletionItem::new("me", CompletionKind::Snippet).snippet(snip).insert("ignorado").key(42)])));
    let item = s.accept_completion().expect("item");
    assert_eq!(item.key, Some(42));
    assert_eq!(s.text(), "x { $match: { ação: 1 } }");
    assert_eq!(s.selected_text(), "ação");
    assert!(s.next_snippet_stop());
    assert_eq!(s.selected_text(), "$match");
    assert!(s.next_snippet_stop());
    assert_eq!((s.caret(), s.has_selection(), s.in_snippet()), (s.text().len(), false, false), "fora do texto vira o fim");
    s.undo();
    assert_eq!(s.text(), "x me");
    // Sem paradas: cursor no fim. No meio de um caractere: volta ao começo dele.
    s.insert_snippet(0..4, &Snippet::new("fim"));
    assert_eq!(shown(&s), "fim|");
    s.insert_snippet(0..3, &Snippet::new("é").stop(1..1));
    assert_eq!(s.caret(), 0);
}

#[test]
fn snippet_marcado_vira_intervalos() {
    assert_eq!(Snippet::parse("f(${1:a}, $2)"), Snippet::new("f(a, )").stop(2..3).stop(5..5).stop(6..6));
    assert_eq!(Snippet::parse("f($1)$0;"), Snippet::new("f();").stop(2..2).stop(3..3));
    assert_eq!(Snippet::parse("\\$1"), Snippet::new("$1"));
}

#[test]
fn escolha_volta_ao_primeiro_quando_a_palavra_muda() {
    let list = |labels: &[&str]| Some(Completion::new(labels.iter().map(|l| CompletionItem::new(*l, CompletionKind::Text)).collect()));
    let chosen = |s: &CodeEditorState| s.completion_items().find(|i| i.2).map(|i| i.0.label.clone()).unwrap();
    let mut s = sql();
    typed(&mut s, "a");
    s.set_completion(list(&["ab", "abc", "abd"]));
    s.completion_move(1);
    assert_eq!(chosen(&s), "abc");
    // Dados novos, mesma palavra: segue o item, não a posição.
    s.set_completion(list(&["aa", "ab", "abc", "abd"]));
    assert_eq!(chosen(&s), "abc");
    typed(&mut s, "b");
    s.set_completion(list(&["ab", "abc", "abd"]));
    assert_eq!(chosen(&s), "ab");
    // Quem não escolheu nada fica no primeiro, mesmo que outro item tome o lugar.
    s.set_completion(list(&["abz", "ab"]));
    assert_eq!(chosen(&s), "abz");
}

#[test]
fn refresh_so_vale_com_a_lista_aberta() {
    let mut s = sql();
    assert!(!s.refresh_completion() && !s.take_refresh());
    s.set_completion(Some(Completion { loading: true, ..Completion::default() }));
    assert!(s.refresh_completion());
    assert!(s.take_refresh());
    assert!(!s.take_refresh(), "um pedido, uma consulta");
    s.refresh_completion();
    s.close_completion();
    assert!(!s.take_refresh(), "fechou antes do render");
}

#[test]
fn cartao_do_mouse_junta_problemas_e_dica() {
    let info = |r: std::ops::Range<usize>, t: &str| Some(HoverInfo { range: r, title: t.into(), detail: String::new() });
    let diags = [Diagnostic::warning(0..20, "varre a tabela").detail("Desempenho"), Diagnostic::error(5..9, "não existe"), Diagnostic::error(30..30, "fim")];
    let c = HoverCard::at(6, &diags, info(4..8, "tabela t")).expect("cartão");
    assert_eq!(c.problems.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(), ["varre a tabela", "não existe"]);
    assert_eq!(c.problems[0].detail, "Desempenho");
    assert!(c.info.is_some());
    assert_eq!(c.range, 5..8, "fora da interseção pergunta de novo");
    // Dica que repete o problema, ou longe do ponto: fora.
    assert_eq!(HoverCard::at(6, &diags, info(5..9, "não existe")).unwrap().info, None);
    assert_eq!(HoverCard::at(25, &diags, info(0..3, "x")), None);
    assert_eq!(HoverCard::at(30, &diags, None).unwrap().problems.len(), 1, "problema vazio");
    assert_eq!(HoverCard::at(25, &diags, info(24..26, "só dica")).unwrap().range, 24..26);
}

#[test]
fn simbolos_de_varios_bytes_nao_quebram_o_sql() {
    let l = Language::sql();
    for text in ["select — 1", "“a” :nome", "€", "é ≠ $1", "日本 😀 @x"] {
        let mut out = Vec::new();
        l.highlight(text, &mut out);
        assert!(out.iter().all(|t| text.get(t.start as usize..t.end as usize).is_some()), "{text}: {out:?}");
    }
    let mut out = Vec::new();
    l.highlight("— :nome", &mut out);
    assert!(out.iter().any(|t| t.kind == TokenKind::Parameter && (t.start, t.end) == (4, 9)), "{out:?}");
}
