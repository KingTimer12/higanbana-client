//! Diff puro: Myers por linhas, palavras, linhas recolhidas e segmentos de pintura.
use super::diff::*;
use super::diff_state::*;
use crate::code::{Token, TokenKind};

/// Reaplica as operações e confere que reconstroem `b` a partir de `a`.
fn apply<T: Clone + PartialEq + std::fmt::Debug>(a: &[T], b: &[T], ops: &[DiffOp]) {
    let mut out = Vec::new();
    let (mut oa, mut ob) = (0, 0);
    for op in ops {
        assert_eq!(op.old.start, oa, "{ops:?}");
        assert_eq!(op.new.start, ob, "{ops:?}");
        match op.tag {
            DiffTag::Equal => {
                assert_eq!(&a[op.old.clone()], &b[op.new.clone()]);
                out.extend_from_slice(&a[op.old.clone()]);
            }
            DiffTag::Delete => assert!(op.new.is_empty()),
            DiffTag::Insert => {
                assert!(op.old.is_empty());
                out.extend_from_slice(&b[op.new.clone()]);
            }
        }
        (oa, ob) = (op.old.end, op.new.end);
    }
    assert_eq!((oa, ob), (a.len(), b.len()));
    assert_eq!(out, b);
}

fn edits(ops: &[DiffOp]) -> usize {
    ops.iter().filter(|o| o.tag != DiffTag::Equal).map(|o| o.old.len() + o.new.len()).sum()
}

#[test]
fn myers_iguais_e_vazios() {
    assert!(diff::<u8>(&[], &[]).is_empty());
    let a = [1, 2, 3];
    assert_eq!(diff(&a, &a), vec![DiffOp { tag: DiffTag::Equal, old: 0..3, new: 0..3 }]);
    assert_eq!(diff(&a, &[]), vec![DiffOp { tag: DiffTag::Delete, old: 0..3, new: 0..0 }]);
    assert_eq!(diff(&[], &a), vec![DiffOp { tag: DiffTag::Insert, old: 0..0, new: 0..3 }]);
}

#[test]
fn myers_exemplo_classico_tem_edicao_minima() {
    let a: Vec<char> = "ABCABBA".chars().collect();
    let b: Vec<char> = "CBABAC".chars().collect();
    let ops = diff(&a, &b);
    apply(&a, &b, &ops);
    assert_eq!(edits(&ops), 5);
}

#[test]
fn myers_reconstroi_casos_variados() {
    let cases: [(&str, &str); 6] = [("abc", "axc"), ("", "xyz"), ("kitten", "sitting"), ("aaaa", "aa"), ("abcdef", "defabc"), ("xaxbxc", "abc")];
    for (a, b) in cases {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let ops = diff(&a, &b);
        apply(&a, &b, &ops);
        // Operações vizinhas do mesmo tipo vêm fundidas.
        assert!(ops.windows(2).all(|w| w[0].tag != w[1].tag), "{ops:?}");
    }
    let ops = diff(&"kitten".chars().collect::<Vec<_>>(), &"sitting".chars().collect::<Vec<_>>());
    assert_eq!(edits(&ops), 5);
}

#[test]
fn myers_grande_com_poucas_mudancas() {
    let a: Vec<u32> = (0..20_000).collect();
    let mut b = a.clone();
    b[500] = 99_999;
    b.insert(10_000, 7);
    b.remove(15_000);
    let ops = diff(&a, &b);
    apply(&a, &b, &ops);
    assert_eq!(edits(&ops), 4);
}

#[test]
fn myers_limite_cai_em_apaga_tudo_insere_tudo() {
    let a: Vec<u32> = (0..3000).collect();
    let b: Vec<u32> = (10_000..13_000).collect();
    let ops = diff_limited(&a, &b, 100);
    apply(&a, &b, &ops);
    assert_eq!(ops.len(), 2);
}

#[test]
fn diff_de_linhas() {
    let ops = diff_lines(&["a", "b", "c"], &["a", "x", "c", "d"]);
    let tags: Vec<_> = ops.iter().map(|o| o.tag).collect();
    assert_eq!(tags, [DiffTag::Equal, DiffTag::Delete, DiffTag::Insert, DiffTag::Equal, DiffTag::Insert]);
}

#[test]
fn palavras_separa_palavra_espaco_e_pontuacao() {
    let s = "let x = foo(a, b);";
    let w: Vec<&str> = split_words(s).into_iter().map(|r| &s[r]).collect();
    assert_eq!(w, ["let", " ", "x", " ", "=", " ", "foo", "(", "a", ",", " ", "b", ")", ";"]);
    let s = "olá  mundo";
    let w: Vec<&str> = split_words(s).into_iter().map(|r| &s[r]).collect();
    assert_eq!(w, ["olá", "  ", "mundo"]);
}

#[test]
fn diff_de_palavras_marca_so_o_que_mudou() {
    let (a, b) = ("let total = soma(a, b);", "let total = soma(a, c, d);");
    let (da, db) = diff_words(a, b);
    assert_eq!(da.iter().map(|r| &a[r.clone()]).collect::<Vec<_>>(), ["b"]);
    assert_eq!(db.iter().map(|r| &b[r.clone()]).collect::<Vec<_>>(), ["c, d"]);
    assert_eq!(diff_words("igual", "igual"), (vec![], vec![]));
}

// ---- estado: linhas, recolhidos, modos ----

fn texts(n: usize) -> (String, String) {
    let old: Vec<String> = (0..n).map(|i| format!("linha {i}")).collect();
    let mut new = old.clone();
    new[n / 2] = "mudou".into();
    (old.join("\n"), new.join("\n"))
}

#[test]
fn estado_vazio_e_identico() {
    let s = DiffState::new("", "");
    assert!(s.is_empty());
    assert!(s.rows().is_empty());
    let s = DiffState::new("a\nb", "a\nb");
    assert!(!s.is_empty());
    assert!(s.is_identical());
    assert_eq!(s.stats(), (0, 0));
}

#[test]
fn unificado_mostra_contexto_e_recolhe_o_resto() {
    let (a, b) = texts(21);
    let mut s = DiffState::new(&a, &b).context(2);
    assert_eq!(s.stats(), (1, 1));
    let kinds: Vec<RowKind> = s.rows().iter().map(|r| r.kind).collect();
    use RowKind::*;
    assert_eq!(kinds, [Fold { block: 0, hidden: 8 }, Equal, Equal, Delete, Insert, Equal, Equal, Fold { block: 2, hidden: 8 }]);
    // Linha apagada aponta a inserida correspondente (diff por palavras).
    let del = s.rows()[3];
    assert_eq!((del.old, del.new), (Some(10), Some(10)));
    assert_eq!(s.old_line(10), "linha 10");
    assert_eq!(s.new_line(10), "mudou");
    s.expand(0);
    assert_eq!(s.rows().len(), 8 - 3 + 10);
    assert_eq!(s.rows()[0].old, Some(0));
    s.collapse_all();
    assert_eq!(s.rows().len(), 8);
    s.expand_all();
    assert_eq!(s.rows().len(), 22);
}

#[test]
fn recolhe_so_quando_esconde_duas_linhas_ou_mais() {
    let (a, b) = texts(7);
    let s = DiffState::new(&a, &b).context(2);
    // 3 iguais antes da mudança: contexto 2 esconde 1, que não vale um "⋯".
    assert!(s.rows().iter().all(|r| !matches!(r.kind, RowKind::Fold { .. })));
}

#[test]
fn lado_a_lado_emparelha_e_preenche() {
    let s = DiffState::new("a\nb\nc\nz", "a\nB\nz").mode(DiffMode::Split);
    let pairs: Vec<_> = s.rows().iter().map(|r| (r.kind, r.old, r.new)).collect();
    assert_eq!(
        pairs,
        [
            (RowKind::Equal, Some(0), Some(0)),
            (RowKind::Change, Some(1), Some(1)),
            (RowKind::Change, Some(2), None),
            (RowKind::Equal, Some(3), Some(2)),
        ]
    );
    let mut s = s;
    s.set_mode(DiffMode::Unified);
    assert_eq!(s.rows().len(), 5);
}

#[test]
fn texto_novo_refaz_o_diff() {
    let mut s = DiffState::new("a", "a");
    assert!(s.is_identical());
    s.set_texts("a", "b");
    assert!(!s.is_identical());
    assert_eq!(s.stats(), (1, 1));
}

#[test]
fn largura_em_colunas_conta_caracteres() {
    let s = DiffState::new("ab\nolá mundo", "x");
    assert_eq!(s.max_columns(), 9);
}

#[test]
fn segmentos_cruzam_fichas_e_mudancas() {
    let toks = [Token::new(0..3, TokenKind::Keyword), Token::new(4..5, TokenKind::Identifier)];
    let segs = segments(9, &toks, std::slice::from_ref(&(2..6)));
    assert_eq!(
        segs,
        vec![
            (0..2, Some(TokenKind::Keyword), false),
            (2..3, Some(TokenKind::Keyword), true),
            (3..4, None, true),
            (4..5, Some(TokenKind::Identifier), true),
            (5..6, None, true),
            (6..9, None, false),
        ]
    );
    assert!(segments(0, &[], &[]).is_empty());
}

#[test]
fn recolhe_um_bloco_so() {
    let (a, b) = texts(21);
    let mut s = DiffState::new(&a, &b).context(2);
    s.expand_all();
    s.collapse(0);
    assert!(!s.is_expanded(0) && s.is_expanded(2));
    assert_eq!(s.rows()[0].kind, RowKind::Fold { block: 0, hidden: 8 });
}

/// Tela do `DiffView` (300×200) com e sem o que o app liga.
fn shown(st: &DiffState, f: impl FnOnce(super::DiffView<'_, DiffState>) -> super::DiffView<'_, DiffState>) -> (Vec<String>, crate::Tree<DiffState>) {
    use crate::components::basic::Component;
    use crate::components::form::test_util::{build, paint, with_cx};
    use crate::prelude::*;
    let mut a = crate::anim::Animator::default();
    let t = build(with_cx(&mut a, |cx| {
        cx.viewport = crate::size(300.0, 200.0);
        div().w(300.0).h(200.0).child(f(super::DiffView::new("d", st, |v: &mut DiffState| v)).render(cx))
    }));
    (paint(&t).texts, t)
}

#[test]
fn sem_barra_e_sem_expandir_o_trecho_so_informa() {
    let (a, b) = texts(21);
    let mut st = DiffState::new(&a, &b).context(2);
    let has = |v: &[String], s: &str| v.iter().any(|x| x == s);
    let (texts, _) = shown(&st, |d| d);
    assert!(has(&texts, "⋯ 8 linhas iguais (clique para expandir)") && has(&texts, "Expandir tudo"));
    let (texts, _) = shown(&st, |d| d.expandable(false));
    assert!(has(&texts, "Unificado") && !has(&texts, "Expandir tudo"));
    let (texts, mut t) = shown(&st, |d| d.expandable(false).toolbar(false));
    assert!(has(&texts, "⋯ 8 linhas iguais") && !has(&texts, "Unificado"));
    crate::components::overlay::tests::click(&mut t, &mut st, crate::point(100.0, 5.0));
    assert!(!st.is_expanded(0));
}

#[test]
fn textos_iguais_viram_leitor_quando_pedido() {
    let st = DiffState::new("um\ndois", "um\ndois");
    let (texts, _) = shown(&st, |d| d);
    assert!(texts.iter().any(|s| s == "Sem diferenças.") && !texts.iter().any(|s| s == "dois"));
    let (texts, _) = shown(&st, |d| d.show_identical(true));
    assert!(texts.iter().any(|s| s == "dois"), "{texts:?}");
}
