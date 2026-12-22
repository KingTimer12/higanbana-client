//! Testes da TreeView: achatamento, filtro, cache, seleção, teclado e render virtualizado.
use super::*;
use crate::anim::Animator;
use crate::components::basic::Component;
use crate::components::overlay::{ContextMenu, MenuItem, MenuState};
use crate::cx::{EventCx, RenderCx};
use crate::gfx::{BackendKind, Stats};
use crate::input::{Key, KeyEvent};
use crate::layout::FakeMeasurer;
use crate::prelude::*;
use crate::{size, Modifiers, MouseButton, Point, TextStyle, Tree};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

/// Árvore de teste: pai → filhos, rótulos e estados especiais.
#[derive(Default)]
struct Data {
    kids: HashMap<NodeId, Vec<NodeId>>,
    names: HashMap<NodeId, String>,
    loading: HashSet<NodeId>,
    error: HashSet<NodeId>,
    more: HashMap<NodeId, usize>,
}

impl Data {
    fn add(&mut self, parent: Option<NodeId>, id: NodeId, name: &str) {
        self.names.insert(id, name.to_owned());
        if let Some(p) = parent {
            self.kids.entry(p).or_default().push(id);
        }
    }

    fn children(&self, id: NodeId) -> Children<'_> {
        if self.loading.contains(&id) {
            return Children::Loading;
        }
        if self.error.contains(&id) {
            return Children::Error("sem conexão");
        }
        match (self.kids.get(&id), self.more.get(&id)) {
            (Some(k), Some(&m)) => Children::Partial(k, m),
            (Some(k), None) => Children::Nodes(k),
            (None, _) => Children::Leaf,
        }
    }

    fn label(&self, id: NodeId) -> &str {
        self.names.get(&id).map_or("", String::as_str)
    }
}

/// 1 db { 2 public { 4 users, 5 orders }, 3 auth { 6 tokens } }, 7 log
fn sample() -> (Data, Vec<NodeId>) {
    let mut d = Data::default();
    d.add(None, 1, "db");
    d.add(Some(1), 2, "public");
    d.add(Some(1), 3, "auth");
    d.add(Some(2), 4, "users");
    d.add(Some(2), 5, "Orders");
    d.add(Some(3), 6, "tokens");
    d.add(None, 7, "log");
    (d, vec![1, 7])
}

fn flat(d: &Data, roots: &[NodeId], open: &[NodeId], filter: &str) -> Vec<(NodeId, u16, RowKind)> {
    let open: HashSet<NodeId> = open.iter().copied().collect();
    flatten(roots, |n| d.children(n), |n| d.label(n), &open, filter).into_iter().map(|r| (r.id, r.depth, r.kind)).collect()
}

fn ids(rows: &[(NodeId, u16, RowKind)]) -> Vec<NodeId> {
    rows.iter().map(|r| r.0).collect()
}

const fn node(expandable: bool, expanded: bool) -> RowKind {
    RowKind::Node { expandable, expanded, matched: false }
}

#[test]
fn achata_so_o_que_esta_aberto() {
    let (d, roots) = sample();
    assert_eq!(flat(&d, &roots, &[], ""), [(1, 0, node(true, false)), (7, 0, node(false, false))]);
    let r = flat(&d, &roots, &[1, 2], "");
    assert_eq!(ids(&r), [1, 2, 4, 5, 3, 7]);
    assert_eq!(r[2], (4, 2, node(false, false)));
    assert_eq!(r[4], (3, 1, node(true, false)));
    // Aberto dentro de fechado não aparece.
    assert_eq!(ids(&flat(&d, &roots, &[2], "")), [1, 7]);
    // Folha em `expanded` não ganha filhos.
    assert_eq!(ids(&flat(&d, &roots, &[7], "")), [1, 7]);
}

#[test]
fn linhas_sinteticas_de_carregando_erro_e_mais() {
    let (mut d, roots) = sample();
    d.loading.insert(2);
    d.error.insert(3);
    d.more.insert(1, 40);
    let r = flat(&d, &roots, &[1, 2, 3], "");
    assert_eq!(r, [
        (1, 0, node(true, true)),
        (2, 1, node(true, true)),
        (2, 2, RowKind::Loading),
        (3, 1, node(true, true)),
        (3, 2, RowKind::Error),
        (1, 1, RowKind::LoadMore(40)),
        (7, 0, node(false, false)),
    ]);
    // `Partial` com 0 restantes não mostra a linha.
    d.more.insert(1, 0);
    assert!(!flat(&d, &roots, &[1], "").iter().any(|r| matches!(r.2, RowKind::LoadMore(_))));
}

#[test]
fn filtro_mantem_ancestrais_e_ignora_caixa() {
    let (d, roots) = sample();
    // "ORD" casa "Orders": ancestrais abertos mesmo fechados no estado.
    let r = flat(&d, &roots, &[], "ORD");
    assert_eq!(ids(&r), [1, 2, 5]);
    assert_eq!(r[0].2, RowKind::Node { expandable: true, expanded: true, matched: false });
    assert_eq!(r[2].2, RowKind::Node { expandable: false, expanded: false, matched: true });
    // Casa dois ramos.
    assert_eq!(ids(&flat(&d, &roots, &[], "s")), [1, 2, 4, 5, 3, 6]);
    // Nada casa.
    assert!(flat(&d, &roots, &[1, 2, 3], "zzz").is_empty());
    // Acerto expandido mostra os filhos sem filtro.
    assert_eq!(ids(&flat(&d, &roots, &[2], "public")), [1, 2, 4, 5]);
    assert_eq!(ids(&flat(&d, &roots, &[], "public")), [1, 2]);
}

#[test]
fn filtro_e_trecho_destacado() {
    assert!(matches_filter("Orders", "ord"));
    assert!(matches_filter("qualquer", ""));
    assert!(!matches_filter("users", "ord"));
    assert_eq!(match_span("public.Orders", "ORD"), Some(7..10));
    assert_eq!(match_span("x", ""), None);
    // Não ASCII: faixa em bytes do texto original.
    let s = "Ação Única";
    let r = match_span(s, "única").expect("casa");
    assert_eq!(&s[r], "Única");
    assert!(matches_filter("CAFÉ", "café"));
}

#[test]
fn cache_so_refaz_quando_abertos_filtro_ou_geracao_mudam() {
    let (d, roots) = sample();
    let calls = Cell::new(0);
    let kids = |n| {
        calls.set(calls.get() + 1);
        d.children(n)
    };
    let mut s = TreeState::new();
    let a = s.rows(0, &roots, kids, |n| d.label(n));
    let b = s.rows(0, &roots, kids, |n| d.label(n));
    assert!(std::rc::Rc::ptr_eq(&a, &b));
    assert_eq!(s.flatten_count(), 1);
    let before = calls.get();
    s.rows(0, &roots, kids, |n| d.label(n));
    assert_eq!(calls.get(), before, "repouso não consulta os filhos");
    s.expand(1);
    assert_eq!(s.rows(0, &roots, kids, |n| d.label(n)).len(), 4);
    assert_eq!(s.flatten_count(), 2);
    assert!(!s.set_filter(""), "mesmo filtro não invalida");
    s.rows(0, &roots, kids, |n| d.label(n));
    assert_eq!(s.flatten_count(), 2);
    s.set_filter("ORD");
    assert_eq!(s.filter(), "ord");
    s.rows(0, &roots, kids, |n| d.label(n));
    assert_eq!(s.flatten_count(), 3);
    s.rows(1, &roots, kids, |n| d.label(n));
    assert_eq!(s.flatten_count(), 4, "geração nova refaz");
    assert!(!s.collapse(99), "fechar o que não estava aberto não invalida");
    s.rows(1, &roots, kids, |n| d.label(n));
    assert_eq!(s.flatten_count(), 4);
}

fn rows_of(s: &TreeState, d: &Data, roots: &[NodeId]) -> std::rc::Rc<[FlatRow]> {
    s.rows(0, roots, |n| d.children(n), |n| d.label(n))
}

fn cmd() -> Modifiers {
    Modifiers::platform_command()
}

fn shift() -> Modifiers {
    Modifiers { shift: true, ..Modifiers::default() }
}

#[test]
fn selecao_com_ctrl_e_shift_sobre_a_lista_achatada() {
    let (d, roots) = sample();
    let mut s = TreeState::new();
    s.set_expanded([1, 2, 3]);
    let rows = rows_of(&s, &d, &roots); // 1 2 4 5 3 6 7
    s.click(2, Mode::Replace, &rows);
    s.click(3, Mode::Extend, &rows);
    assert_eq!(s.selected.iter().copied().collect::<Vec<_>>(), [2, 3, 4, 5]);
    s.click(7, Mode::Toggle, &rows);
    assert!(s.is_selected(7) && s.anchor == Some(7));
    s.click(7, Mode::Toggle, &rows);
    assert!(!s.is_selected(7));
    // AddExtend soma a faixa desde a âncora (7) até 6.
    s.click(2, Mode::Replace, &rows);
    s.click(7, Mode::Toggle, &rows);
    s.click(6, Mode::AddExtend, &rows);
    assert_eq!(s.selected.iter().copied().collect::<Vec<_>>(), [2, 6, 7]);
    assert_eq!(Mode::from_modifiers(cmd()), Mode::Toggle);
    assert_eq!(Mode::from_modifiers(shift()), Mode::Extend);
    s.select_all(&rows);
    assert_eq!(s.selected.len(), 7);
}

fn key(s: &mut TreeState, rows: &[FlatRow], k: Key, mods: Modifiers) -> TreeKey {
    s.key(&KeyEvent::new(k, mods), rows, 3)
}

#[test]
fn setas_movem_abrem_fecham_e_sobem_ao_pai() {
    let (d, roots) = sample();
    let mut s = TreeState::new();
    let none = Modifiers::default();
    let rows = rows_of(&s, &d, &roots);
    assert_eq!(key(&mut s, &rows, Key::Down, none), TreeKey::Moved(0), "sem foco vai ao primeiro");
    assert_eq!(key(&mut s, &rows, Key::Right, none), TreeKey::Expanded(1));
    let rows = rows_of(&s, &d, &roots); // 1 2 3 7
    assert_eq!(key(&mut s, &rows, Key::Right, none), TreeKey::Moved(1), "aberto: vai ao primeiro filho");
    assert_eq!(s.focus, Some(2));
    assert_eq!(key(&mut s, &rows, Key::Right, none), TreeKey::Expanded(2));
    let rows = rows_of(&s, &d, &roots); // 1 2 4 5 3 7
    assert_eq!(key(&mut s, &rows, Key::Down, none), TreeKey::Moved(2));
    assert_eq!(key(&mut s, &rows, Key::Right, none), TreeKey::Ignored, "folha");
    assert_eq!(key(&mut s, &rows, Key::Left, none), TreeKey::Moved(1), "folha: sobe ao pai");
    assert_eq!(key(&mut s, &rows, Key::Left, none), TreeKey::Collapsed(2));
    let rows = rows_of(&s, &d, &roots); // 1 2 3 7
    assert_eq!(key(&mut s, &rows, Key::End, none), TreeKey::Moved(3));
    assert_eq!(key(&mut s, &rows, Key::Down, none), TreeKey::Moved(3), "preso no fim");
    assert_eq!(key(&mut s, &rows, Key::Home, none), TreeKey::Moved(0));
    assert_eq!(key(&mut s, &rows, Key::Left, none), TreeKey::Collapsed(1));
    let rows = rows_of(&s, &d, &roots);
    assert_eq!(key(&mut s, &rows, Key::Left, none), TreeKey::Ignored, "raiz fechada");
    assert_eq!(key(&mut s, &rows, Key::Enter, none), TreeKey::Activate(1));
}

#[test]
fn shift_estende_e_page_anda_uma_pagina() {
    let (d, roots) = sample();
    let mut s = TreeState::new();
    s.set_expanded([1, 2, 3]);
    let rows = rows_of(&s, &d, &roots); // 1 2 4 5 3 6 7
    s.click(2, Mode::Replace, &rows);
    key(&mut s, &rows, Key::Down, shift());
    key(&mut s, &rows, Key::Down, shift());
    assert_eq!(s.selected.iter().copied().collect::<Vec<_>>(), [2, 4, 5]);
    assert_eq!(s.anchor, Some(2));
    key(&mut s, &rows, Key::Up, shift());
    assert_eq!(s.selected.len(), 2);
    assert_eq!(key(&mut s, &rows, Key::PageDown, Modifiers::default()), TreeKey::Moved(5));
    assert_eq!(s.selected.len(), 1);
    assert_eq!(key(&mut s, &rows, Key::PageUp, Modifiers::default()), TreeKey::Moved(2));
    assert_eq!(key(&mut s, &rows, Key::Char('a'), cmd()), TreeKey::SelectAll);
    assert_eq!(s.selected.len(), 7);
}

#[test]
fn setas_pulam_linhas_sinteticas() {
    let (mut d, roots) = sample();
    d.loading.insert(2);
    let mut s = TreeState::new();
    s.set_expanded([1, 2]);
    let rows = rows_of(&s, &d, &roots); // 1 2 (carregando) 3 7
    s.click(2, Mode::Replace, &rows);
    assert_eq!(key(&mut s, &rows, Key::Down, Modifiers::default()), TreeKey::Moved(3));
    assert_eq!(s.focus, Some(3));
    assert_eq!(key(&mut s, &rows, Key::Up, Modifiers::default()), TreeKey::Moved(1));
    s.click(1, Mode::Replace, &rows);
    s.click(3, Mode::Extend, &rows);
    assert_eq!(s.selected.iter().copied().collect::<Vec<_>>(), [1, 2, 3], "faixa não inclui sintéticas");
}

#[test]
fn type_ahead_cicla_pelas_iniciais() {
    let (d, roots) = sample();
    let mut s = TreeState::new();
    s.set_expanded([1, 2, 3]);
    let rows = rows_of(&s, &d, &roots); // db public users Orders auth tokens log
    let none = Modifiers::default();
    assert_eq!(key(&mut s, &rows, Key::Char('o'), none), TreeKey::Moved(3), "ignora caixa");
    assert_eq!(key(&mut s, &rows, Key::Char('t'), none), TreeKey::Moved(5));
    assert_eq!(key(&mut s, &rows, Key::Char('d'), none), TreeKey::Moved(0), "cicla ao início");
    assert_eq!(s.typeahead, Some('d'));
    assert_eq!(key(&mut s, &rows, Key::Char('z'), none), TreeKey::Ignored);
    assert_eq!(s.focus, Some(1));
    assert_eq!(key(&mut s, &rows, Key::Char('t'), cmd()), TreeKey::Ignored, "com command não é type-ahead");
}

#[test]
fn soltar_por_tercos_da_linha() {
    assert_eq!(DropPosition::from_fraction(0.0), DropPosition::Before);
    assert_eq!(DropPosition::from_fraction(0.3), DropPosition::Before);
    assert_eq!(DropPosition::from_fraction(0.5), DropPosition::Inside);
    assert_eq!(DropPosition::from_fraction(0.7), DropPosition::After);
    assert_eq!(DropPosition::from_fraction(1.0), DropPosition::After);
}

#[test]
fn abrir_marca_a_entrada_e_fechar_nao() {
    let mut s = TreeState::new();
    assert!(s.toggle(5));
    let e = s.entering.expect("entrando");
    assert_eq!(e.parent, 5);
    assert!(!s.toggle(5));
    assert_eq!(s.entering, Some(e));
    s.expand(6);
    assert_eq!(s.entering.map(|e| (e.parent, e.serial)), Some((6, e.serial + 1)));
}

#[test]
fn abrir_lista_vazia_nao_mostra_linha_nenhuma() {
    let (mut d, roots) = sample();
    d.kids.insert(7, Vec::new());
    assert_eq!(flat(&d, &roots, &[7], ""), [(1, 0, node(true, false)), (7, 0, node(true, true))]);
}

#[test]
fn estado_aparece_junto_dos_filhos() {
    let (mut d, roots) = sample();
    d.loading.insert(3);
    let state = |n: NodeId| match n {
        1 => Some(ChildState::Error("caiu")),
        2 | 3 | 7 => Some(ChildState::Loading),
        _ => None,
    };
    let opts = FlattenOpts { child_state: Some(&state), matches: None };
    let mut s = TreeState::new();
    s.set_expanded([1, 2, 3, 7]);
    let rows = s.rows_with(0, &roots, |n| d.children(n), |n| d.label(n), opts);
    let got: Vec<_> = rows.iter().map(|r| (r.id, r.depth, r.kind)).collect();
    assert_eq!(got, [
        (1, 0, node(true, true)),
        (1, 1, RowKind::Error),
        (2, 1, node(true, true)),
        (2, 2, RowKind::Loading),
        (4, 2, node(false, false)),
        (5, 2, node(false, false)),
        (3, 1, node(true, true)),
        (3, 2, RowKind::Loading), // `Children::Loading` + `ChildState::Loading`: uma linha só
        (7, 0, node(true, true)), // folha com estado vira expansível
        (7, 1, RowKind::Loading),
    ]);
    // → num nó aberto passa por cima da linha de estado até o primeiro filho.
    s.click(1, Mode::Replace, &rows);
    assert_eq!(key(&mut s, &rows, Key::Right, Modifiers::default()), TreeKey::Moved(2));
    s.click(3, Mode::Replace, &rows);
    assert_eq!(key(&mut s, &rows, Key::Right, Modifiers::default()), TreeKey::Ignored);
}

#[test]
fn filtro_do_app_no_lugar_do_rotulo() {
    let (d, roots) = sample();
    // Busca num texto que não é o rótulo.
    let by = |n: NodeId, q: &str| matches_filter(if n == 6 { "sessões" } else { "" }, q);
    let opts = FlattenOpts { child_state: None, matches: Some(&by) };
    let rows = flatten_with(&roots, |n| d.children(n), |n| d.label(n), &HashSet::new(), "sess", opts);
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 3, 6]);
}

// ---- render ----

/// 100 raízes × 1000 filhos: 100 100 linhas abertas.
struct G {
    tree: TreeState,
    roots: Vec<NodeId>,
    kids: Vec<Vec<NodeId>>,
    toggled: Vec<(NodeId, bool)>,
    menu: Option<NodeId>,
    dropped: Vec<(Vec<NodeId>, NodeId, DropPosition)>,
    by_click: bool,
    activated: Vec<NodeId>,
    ctx: MenuState,
    picked: Vec<NodeId>,
}

fn big() -> G {
    let roots: Vec<NodeId> = (0..100).collect();
    let kids = (0..100u64).map(|r| (0..1000u64).map(|k| 1000 + r * 1000 + k).collect()).collect();
    let mut tree = TreeState::new();
    tree.set_expanded(roots.iter().copied());
    G { tree, roots, kids, toggled: Vec::new(), menu: None, dropped: Vec::new(), by_click: false, activated: Vec::new(), ctx: MenuState::default(), picked: Vec::new() }
}

fn view(v: &G, cx: &mut RenderCx<'_, G>) -> Element<G> {
    let t = TreeView::new("t", &v.tree, |v: &mut G| &mut v.tree, &v.roots, |n| if n < 100 { Children::Nodes(&v.kids[n as usize]) } else { Children::Leaf }, |n| format!("nó {n}").into())
        .draggable(|_| true)
        .toggle_on_click(v.by_click)
        .detail(|n| (n == 0).then(|| "detalhe".into()))
        .on_activate(|v: &mut G, n, _| v.activated.push(n))
        .context_menu(&v.ctx, |v: &mut G| &mut v.ctx, |n| if n == 1 { Vec::new() } else { vec![MenuItem::action("Abrir", move |v: &mut G, _| v.picked.push(n))] })
        .on_toggle(|v: &mut G, n, open, _| v.toggled.push((n, open)))
        .on_context_menu(|v: &mut G, n, _, _| v.menu = Some(n))
        .on_drop(|v: &mut G, ids, target, pos, _| v.dropped.push((ids.to_vec(), target, pos)))
        .render(cx);
    div().size_full().child(t)
}

fn frame(tree: &mut Tree<G>, v: &G, anim: &mut Animator) {
    let theme = Theme::dark();
    anim.begin();
    let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Stats::default(), anim);
    cx.load_tree_state(tree, size(800.0, 600.0));
    let root = view(v, &mut cx);
    drop(cx);
    anim.end();
    tree.rebuild(root, &TextStyle::default(), size(800.0, 600.0), &mut FakeMeasurer);
}

#[test]
fn so_constroi_as_linhas_visiveis_em_cem_mil_nos() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let v = big();
    frame(&mut tree, &v, &mut anim);
    frame(&mut tree, &v, &mut anim);
    assert_eq!(v.tree.cached_rows().map(|r| r.len()), Some(100_100));
    let n = tree.len();
    assert!(n < 600, "{n} nós");
    let list = TreeView::<G>::list_id("t");
    tree.scroll_to(list, TREE_ROW_H * 50_000.0);
    frame(&mut tree, &v, &mut anim);
    assert!(tree.len() < 600);
    assert_eq!(v.tree.flatten_count(), 1, "rolar não refaz o achatamento");
}

#[test]
fn clique_escolhe_o_no_sob_o_ponteiro_e_botao_direito_abre_o_menu() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = big();
    frame(&mut tree, &v, &mut anim);
    frame(&mut tree, &v, &mut anim);
    let list = TreeView::<G>::list_id("t");
    let b = tree.rect(tree.find(list).expect("lista"));
    tree.scroll_to(list, TREE_ROW_H * 2000.0);
    frame(&mut tree, &v, &mut anim);
    // Linha 2002 = filho 1000 + 1·1000 + 999 da raiz 1? Linhas: raiz r em r·1001.
    let p = Point { x: b.origin.x + 200.0, y: b.origin.y + TREE_ROW_H * 2.5 };
    let mut cx = EventCx::default();
    tree.mouse_down(p, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    tree.mouse_up(p, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    let rows = v.tree.cached_rows().expect("linhas");
    assert_eq!(v.tree.focus, Some(rows[2002].id));
    let q = Point { x: p.x, y: p.y + TREE_ROW_H };
    tree.mouse_down(q, MouseButton::Right, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.menu, Some(rows[2003].id));
    assert!(v.tree.is_selected(rows[2003].id));
}

#[test]
fn teclado_abre_e_avisa_o_app() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = big();
    v.tree.set_expanded([]);
    frame(&mut tree, &v, &mut anim);
    frame(&mut tree, &v, &mut anim);
    tree.focus(crate::ElementId::from("t"));
    let mut cx = EventCx::default();
    tree.key_down(&KeyEvent::new(Key::Down, Modifiers::default()), &mut v, &mut cx);
    tree.key_down(&KeyEvent::new(Key::Right, Modifiers::default()), &mut v, &mut cx);
    assert_eq!(v.toggled, [(0, true)]);
    frame(&mut tree, &v, &mut anim);
    assert_eq!(v.tree.cached_rows().map(|r| r.len()), Some(1100));
    assert_eq!(v.tree.flatten_count(), 2);
}

/// Clique completo na linha `row`, a `x` px da borda da lista.
fn click_row(tree: &mut Tree<G>, v: &mut G, x: f32, row: f32, mods: Modifiers) {
    let b = tree.rect(tree.find(TreeView::<G>::list_id("t")).expect("lista"));
    let p = Point { x: b.origin.x + x, y: b.origin.y + TREE_ROW_H * (row + 0.5) };
    let mut cx = EventCx::default();
    tree.mouse_down(p, MouseButton::Left, mods, v, &mut cx);
    tree.mouse_up(p, MouseButton::Left, mods, v, &mut cx);
}

#[test]
fn clique_simples_alterna_uma_vez_e_o_duplo_tambem_ativa() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = big();
    v.tree.set_expanded([]);
    let none = Modifiers::default();
    // Sem a opção: um clique só escolhe, o duplo alterna e ativa.
    frame(&mut tree, &v, &mut anim);
    frame(&mut tree, &v, &mut anim);
    click_row(&mut tree, &mut v, 200.0, 3.0, none);
    assert!(v.toggled.is_empty());
    click_row(&mut tree, &mut v, 200.0, 3.0, none);
    assert_eq!((v.toggled.clone(), v.activated.clone()), (vec![(3, true)], vec![3]));
    // Com ela.
    (v.by_click, v.toggled, v.activated) = (true, Vec::new(), Vec::new());
    v.tree.set_expanded([]);
    frame(&mut tree, &v, &mut anim);
    click_row(&mut tree, &mut v, 200.0, 2.0, none);
    assert_eq!(v.toggled, [(2, true)]);
    click_row(&mut tree, &mut v, 200.0, 2.0, none);
    assert_eq!(v.toggled, [(2, true)], "o segundo clique do duplo não desfaz");
    assert_eq!(v.activated, [2]);
    click_row(&mut tree, &mut v, 200.0, 2.0, none);
    assert_eq!(v.toggled, [(2, true), (2, false)], "o terceiro já é outro clique");
    click_row(&mut tree, &mut v, 200.0, 1.0, cmd());
    assert_eq!(v.toggled.len(), 2, "com modificador só mexe na seleção");
    // Chevron: alterna ao apertar e a linha não repete ao soltar.
    click_row(&mut tree, &mut v, 14.0, 0.0, none);
    assert_eq!(v.toggled[2..], [(0, true)]);
}

#[test]
fn arrastar_nao_alterna_com_clique_simples() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = big();
    v.by_click = true;
    v.tree.set_expanded([]);
    frame(&mut tree, &v, &mut anim);
    frame(&mut tree, &v, &mut anim);
    let b = tree.rect(tree.find(TreeView::<G>::list_id("t")).expect("lista"));
    let at = |r: f32| Point { x: b.origin.x + 200.0, y: b.origin.y + TREE_ROW_H * r };
    let (mut cx, m) = (EventCx::default(), Modifiers::default());
    tree.mouse_down(at(0.5), MouseButton::Left, m, &mut v, &mut cx);
    tree.pointer_move(at(2.0), m, &mut v, &mut cx);
    tree.pointer_move(at(3.5), m, &mut v, &mut cx);
    tree.mouse_up(at(3.5), MouseButton::Left, m, &mut v, &mut cx);
    assert_eq!(v.dropped.len(), 1);
    assert!(v.toggled.is_empty());
}

#[test]
fn menu_de_contexto_traz_os_itens_do_no() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = big();
    v.tree.set_expanded([]);
    frame(&mut tree, &v, &mut anim);
    frame(&mut tree, &v, &mut anim);
    let b = tree.rect(tree.find(TreeView::<G>::list_id("t")).expect("lista"));
    let mut cx = EventCx::default();
    let right = |r: f32| Point { x: b.origin.x + 100.0, y: b.origin.y + TREE_ROW_H * (r + 0.5) };
    tree.mouse_down(right(4.0), MouseButton::Right, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.ctx.target().key, Some(4));
    frame(&mut tree, &v, &mut anim);
    let before = v.tree.focus;
    tree.key_down(&KeyEvent::new(Key::Char('n'), Modifiers::default()), &mut v, &mut cx);
    assert_eq!(v.tree.focus, before, "tecla no menu não anda na árvore");
    let item = ContextMenu::<G>::item_id(TreeView::<G>::menu_id("t"), 0, 0);
    let r = tree.rect(tree.find(item).expect("item do menu"));
    let p = Point { x: r.origin.x + 10.0, y: r.origin.y + 10.0 };
    tree.mouse_down(p, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    tree.mouse_up(p, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.picked, [4]);
    assert!(!v.ctx.is_open());
    // Nó sem itens: nada abre.
    tree.mouse_down(right(1.0), MouseButton::Right, Modifiers::default(), &mut v, &mut cx);
    frame(&mut tree, &v, &mut anim);
    assert_eq!(tree.overlay_count(), 0);
}

#[test]
fn em_repouso_nao_pede_quadros() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = big();
    v.tree.set_expanded([0]);
    v.tree.entering = None;
    for _ in 0..3 {
        frame(&mut tree, &v, &mut anim);
    }
    assert!(!anim.is_active(), "nada anima em repouso");
}

#[test]
fn arrastar_a_selecao_solta_por_tercos_e_esc_cancela() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = big();
    frame(&mut tree, &v, &mut anim);
    frame(&mut tree, &v, &mut anim);
    let list = TreeView::<G>::list_id("t");
    let b = tree.rect(tree.find(list).expect("lista"));
    let y = |row: f32| b.origin.y + TREE_ROW_H * row;
    let x = b.origin.x + 200.0;
    let rows = v.tree.cached_rows().expect("linhas");
    // Escolhe as linhas 1 e 2 e arrasta a 1 até o terço de baixo da linha 5.
    let rows_c = rows.clone();
    v.tree.click(rows_c[1].id, Mode::Replace, &rows_c);
    v.tree.click(rows_c[2].id, Mode::Extend, &rows_c);
    frame(&mut tree, &v, &mut anim);
    let mut cx = EventCx::default();
    tree.mouse_down(Point { x, y: y(1.5) }, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    tree.pointer_move(Point { x, y: y(3.0) }, Modifiers::default(), &mut v, &mut cx);
    tree.pointer_move(Point { x, y: y(5.9) }, Modifiers::default(), &mut v, &mut cx);
    tree.mouse_up(Point { x, y: y(5.9) }, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.dropped, [(vec![rows[1].id, rows[2].id], rows[5].id, DropPosition::After)]);
    assert_eq!(v.tree.selected.len(), 2, "clique numa escolhida não desfaz a seleção");
    // Esc no meio do arraste cancela.
    frame(&mut tree, &v, &mut anim);
    tree.mouse_down(Point { x, y: y(1.5) }, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    tree.pointer_move(Point { x, y: y(4.5) }, Modifiers::default(), &mut v, &mut cx);
    tree.key_down(&KeyEvent::new(Key::Escape, Modifiers::default()), &mut v, &mut cx);
    tree.mouse_up(Point { x, y: y(4.5) }, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.dropped.len(), 1);
}

#[test]
fn linha_com_a_aparencia_do_app() {
    use crate::components::form::test_util::paint;
    let tinta = Color::from_hex("#123456").unwrap();
    let v = {
        let mut v = big();
        v.tree.set_expanded([0]);
        v.tree.entering = None;
        v.tree.selected.insert(1000);
        v
    };
    let build = |tree: &mut Tree<G>, custom: bool| {
        let theme = Theme::dark();
        let mut anim = Animator::default();
        anim.begin();
        let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Stats::default(), &mut anim);
        cx.load_tree_state(tree, size(300.0, 200.0));
        let mut t = TreeView::new("t", &v.tree, |v: &mut G| &mut v.tree, &v.roots, |n| if n < 100 { Children::Nodes(&v.kids[n as usize]) } else { Children::Leaf }, |n| format!("nó {n}").into())
            .icon(|_| Some("folder"))
            .detail(|n| (n == 1000).then(|| "42".into()));
        if custom {
            t = t.icon_color(move |n| (n == 1000).then_some(tinta)).label_weight(|n| (n == 0).then_some(600)).detail_right(true).detail_font("Mono").indent(14.0).row_inset(6.0, 1.0);
        }
        let root = div().size_full().child(t.render(&mut cx));
        drop(cx);
        tree.rebuild(root, &TextStyle::default(), size(300.0, 200.0), &mut FakeMeasurer);
    };
    let of = |t: &Tree<G>, s: &str| (0..t.len()).find(|&i| t.text_shown(i) == s).map(|i| t.rect(i)).unwrap_or_else(|| panic!("{s} não está na tela"));
    let sel = |t: &Tree<G>| paint(t).quads.iter().map(|q| q.0).find(|r| r.origin.y >= TREE_ROW_H && r.origin.y < 2.0 * TREE_ROW_H && r.size.width > 200.0).expect("fundo da escolhida");

    let mut t = Tree::new();
    build(&mut t, false);
    build(&mut t, false);
    let (r, d, l) = (sel(&t), of(&t, "42"), of(&t, "nó 1000"));
    assert_eq!((r.origin.x, r.origin.y, r.size.width, r.size.height), (0.0, TREE_ROW_H, 300.0, TREE_ROW_H));
    assert!(d.origin.x < 200.0, "logo depois do rótulo");
    let step = l.origin.x - of(&t, "nó 0").origin.x;
    assert_eq!(step, 16.0);

    build(&mut t, true);
    let (r, d) = (sel(&t), of(&t, "42"));
    assert_eq!((r.origin.x, r.origin.y, r.size.width, r.size.height), (6.0, TREE_ROW_H + 1.0, 288.0, TREE_ROW_H - 2.0));
    assert_eq!(d.origin.x + d.size.width, 300.0 - 6.0 - 8.0, "encostado à direita");
    assert_eq!(of(&t, "nó 1000").origin.x - of(&t, "nó 0").origin.x, 14.0);
    // A faixa inteira é clicável, também fora do fundo.
    let mut w = big();
    let mut cx = EventCx::default();
    w.tree.set_expanded([0]);
    let _ = w.tree.rows(0, &w.roots, |n| if n < 100 { Children::Nodes(&w.kids[n as usize]) } else { Children::Leaf }, |_| "");
    t.mouse_down(Point { x: 2.0, y: TREE_ROW_H * 2.0 + 0.5 }, MouseButton::Left, Modifiers::default(), &mut w, &mut cx);
    assert_eq!(w.tree.focus, Some(1001));
}

/// 0 abre com o clique; 1 e os outros, só pelo chevron.
fn clickable(v: &mut G, cx: &mut RenderCx<'_, G>) -> Element<G> {
    let t = TreeView::new("t", &v.tree, |v: &mut G| &mut v.tree, &v.roots, |n| if n < 100 { Children::Nodes(&v.kids[n as usize]) } else { Children::Leaf }, |n| format!("nó {n}").into())
        .toggle_on_click_if(|n| n == 0)
        .draggable(|_| true)
        .on_toggle(|v: &mut G, n, open, _| v.toggled.push((n, open)))
        .on_click(|v: &mut G, n, _| v.picked.push(n))
        .on_activate(|v: &mut G, n, _| v.activated.push(n))
        .on_drop(|v: &mut G, ids, target, pos, _| v.dropped.push((ids.to_vec(), target, pos)))
        .tooltip(|n| (n < 2).then(|| format!("dica {n}").into()));
    div().size_full().child(t.render(cx))
}

fn closed() -> G {
    let mut v = big();
    v.tree.set_expanded([]);
    v
}

fn headless(v: &mut G) -> crate::testing::Headless<G> {
    let mut h = crate::testing::Headless::with_render(400.0, 300.0, clickable);
    h.settle(v);
    h
}

fn at(x: f32, row: f32) -> Point {
    Point { x, y: TREE_ROW_H * (row + 0.5) }
}

fn click_at(h: &mut crate::testing::Headless<G>, v: &mut G, p: Point, mods: Modifiers) {
    h.dispatch(v, |t, v, cx| {
        t.mouse_down(p, MouseButton::Left, mods, v, cx);
        t.mouse_up(p, MouseButton::Left, mods, v, cx);
    });
    h.settle(v);
}

#[test]
fn on_click_e_da_linha_e_o_chevron_so_abre() {
    let mut v = closed();
    let mut h = headless(&mut v);
    let none = Modifiers::default();
    click_at(&mut h, &mut v, at(200.0, 1.0), none);
    assert_eq!((v.picked.clone(), v.toggled.len(), v.tree.focus), (vec![1], 0, Some(1)));
    click_at(&mut h, &mut v, at(200.0, 1.0), none);
    assert_eq!((v.picked.clone(), v.activated.clone()), (vec![1], vec![1]), "o duplo chama uma vez e ativa");
    assert!(v.toggled.is_empty(), "nem o duplo clique abre");
    click_at(&mut h, &mut v, at(14.0, 1.0), none);
    assert_eq!((v.picked.len(), v.toggled.clone()), (1, vec![(1, true)]), "o chevron não é clique da linha");
    click_at(&mut h, &mut v, at(200.0, 0.0), cmd());
    assert_eq!(v.picked.len(), 1, "com modificador só mexe na seleção");
    // Quem abre com o clique também avisa; folhas também.
    click_at(&mut h, &mut v, at(200.0, 0.0), none);
    assert_eq!((v.picked.clone(), v.toggled.last()), (vec![1, 0], Some(&(0, true))));
    click_at(&mut h, &mut v, at(200.0, 2.0), none);
    assert_eq!(v.picked.last(), Some(&1001));
    // Arrastar não é clicar.
    h.dispatch(&mut v, |t, v, cx| {
        t.mouse_down(at(200.0, 1.0), MouseButton::Left, none, v, cx);
        t.pointer_move(at(200.0, 3.0), none, v, cx);
        t.mouse_up(at(200.0, 4.0), MouseButton::Left, none, v, cx);
    });
    assert_eq!((v.picked.len(), v.dropped.len()), (3, 1));
}

#[test]
fn dica_da_linha_espera_troca_de_no_e_some_no_clique() {
    use std::time::Duration;
    let mut v = closed();
    let mut h = headless(&mut v);
    let none = Modifiers::default();
    let go = |h: &mut crate::testing::Headless<G>, v: &mut G, row: f32| {
        h.dispatch(v, |t, v, cx| t.pointer_move(at(200.0, row), none, v, cx));
    };
    let shown = |h: &crate::testing::Headless<G>, s: &str| (0..h.tree.len()).any(|i| h.tree.text_shown(i) == s);
    go(&mut h, &mut v, 0.0);
    h.advance(&mut v, Duration::from_millis(300));
    assert!(!shown(&h, "dica 0"));
    h.advance(&mut v, Duration::from_millis(300));
    assert!(shown(&h, "dica 0"));
    go(&mut h, &mut v, 1.0);
    h.advance(&mut v, Duration::from_millis(400));
    assert!(!shown(&h, "dica 0") && !shown(&h, "dica 1"), "a de cima sai, a nova espera");
    h.advance(&mut v, Duration::from_millis(300));
    assert!(shown(&h, "dica 1"));
    let y = (0..h.tree.len()).find(|&i| h.tree.text_shown(i) == "dica 1").map(|i| h.tree.rect(i).origin.y).unwrap();
    assert!(y >= 2.0 * TREE_ROW_H && y < 3.5 * TREE_ROW_H, "logo abaixo da linha: {y}");
    click_at(&mut h, &mut v, at(200.0, 1.0), none);
    h.advance(&mut v, Duration::from_secs(1));
    assert!(!shown(&h, "dica 1"), "o clique esconde");
    // Sem dica para o nó, nada espera; sair antes do prazo cancela.
    go(&mut h, &mut v, 5.0);
    assert_eq!(h.pending_timers(), 0);
    go(&mut h, &mut v, 0.0);
    assert_eq!(h.pending_timers(), 1);
    go(&mut h, &mut v, 5.0);
    assert_eq!(h.pending_timers(), 0);
}

#[test]
fn cor_do_detalhe_e_do_ponto() {
    struct Cores(Vec<(String, Color)>, Vec<Color>);
    impl crate::paint::Canvas for Cores {
        fn quad(&mut self, q: &crate::Quad) {
            self.1.push(q.fill);
        }
        fn image(&mut self, _: &ImageSource, _: crate::Rect, _: crate::Corners<f32>, _: Color) {}
        fn text(&mut self, t: &str, _: &TextStyle, _: Point, _: Option<f32>, c: Color) {
            self.0.push((t.into(), c));
        }
        fn push_clip(&mut self, _: crate::Rect) {}
        fn pop_clip(&mut self) {}
        fn layer(&mut self) {}
    }
    let (a, b) = (Color::from_hex("#123456").unwrap(), Color::from_hex("#654321").unwrap().alpha(0.4));
    let mut v = closed();
    let mut h = crate::testing::Headless::with_render(400.0, 300.0, move |v: &mut G, cx| {
        TreeView::new("t", &v.tree, |v: &mut G| &mut v.tree, &v.roots, |_| Children::Leaf, |n| format!("nó {n}").into())
            .detail(|n| (n < 2).then(|| format!("d{n}").into()))
            .detail_color(move |n| (n == 0).then_some(a))
            .status(|n| (n < 2).then_some(NodeStatus::Connected))
            .status_color(move |n| (n == 0).then_some(b))
            .render(cx)
    });
    h.settle(&mut v);
    let mut c = Cores(Vec::new(), Vec::new());
    h.tree.paint(&mut c);
    let of = |s: &str| c.0.iter().find(|t| t.0 == s).unwrap().1;
    let t = Theme::dark();
    assert_eq!((of("d0"), of("d1")), (a, t.muted_foreground));
    assert!(c.1.contains(&b) && c.1.contains(&t.success), "{:?}", c.1);
}
