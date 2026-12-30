//! Testes da DataGrid: equivalência da seleção em retângulos com o conjunto do Violet,
//! extensões (coluna, arraste, teclado), cópia portada do Violet e render virtualizado.
use super::*;
use crate::anim::Animator;
use crate::cx::{EventCx, RenderCx};
use crate::gfx::{BackendKind, Stats};
use crate::input::{Key, KeyEvent};
use crate::layout::FakeMeasurer;
use crate::prelude::*;
use crate::components::basic::Component;
use crate::{size, Modifiers, MouseButton, Point, TextStyle, Tree};
use std::collections::BTreeSet;

/// O `Selection` original do Violet (conjunto de células), como referência.
#[derive(Default)]
struct Reference {
    cells: BTreeSet<CellPos>,
    focus: Option<CellPos>,
    anchor: Option<CellPos>,
}

impl Reference {
    fn click(&mut self, cell: CellPos, mode: Mode) {
        let anchor = self.anchor.unwrap_or(cell);
        match mode {
            Mode::Replace => {
                self.cells.clear();
                self.cells.insert(cell);
                self.anchor = Some(cell);
            }
            Mode::Toggle => {
                if !self.cells.remove(&cell) {
                    self.cells.insert(cell);
                }
                self.anchor = Some(cell);
            }
            Mode::Extend => {
                self.cells.clear();
                self.add_block(anchor, cell);
            }
            Mode::AddExtend => self.add_block(anchor, cell),
        }
        self.focus = self.cells.contains(&cell).then_some(cell);
    }

    fn click_row(&mut self, row: usize, columns: usize, mode: Mode) {
        let last = columns - 1;
        let anchor = self.anchor.map_or(row, |(row, _)| row);
        match mode {
            Mode::Replace => {
                self.cells.clear();
                self.add_block((row, 0), (row, last));
                self.anchor = Some((row, 0));
            }
            Mode::Toggle => {
                if (0..columns).all(|c| self.cells.contains(&(row, c))) {
                    self.cells.retain(|(r, _)| *r != row);
                } else {
                    self.add_block((row, 0), (row, last));
                }
                self.anchor = Some((row, 0));
            }
            Mode::Extend => {
                self.cells.clear();
                self.add_block((anchor, 0), (row, last));
            }
            Mode::AddExtend => self.add_block((anchor, 0), (row, last)),
        }
        self.focus = None;
    }

    fn add_block(&mut self, from: CellPos, to: CellPos) {
        for r in from.0.min(to.0)..=from.0.max(to.0) {
            for c in from.1.min(to.1)..=from.1.max(to.1) {
                self.cells.insert((r, c));
            }
        }
        if self.anchor.is_none() {
            self.anchor = Some(from);
        }
    }
}

/// Gerador pseudoaleatório determinístico (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

const MODES: [Mode; 4] = [Mode::Replace, Mode::Toggle, Mode::Extend, Mode::AddExtend];

#[test]
fn retangulos_equivalem_ao_conjunto_do_violet() {
    for seed in 1..60u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let (mut a, mut b) = (Selection::default(), Reference::default());
        for _ in 0..40 {
            let mode = MODES[rng.next(4)];
            if rng.next(4) == 0 {
                let row = rng.next(8);
                a.click_row(row, 6, mode);
                b.click_row(row, 6, mode);
            } else {
                let cell = (rng.next(8), rng.next(6));
                a.click(cell, mode);
                b.click(cell, mode);
            }
            let want: Vec<CellPos> = b.cells.iter().copied().collect();
            assert_eq!(a.cells().collect::<Vec<_>>(), want, "semente {seed}");
            assert_eq!(a.len(), want.len());
            assert_eq!(a.focus, b.focus);
            assert_eq!(a.anchor(), b.anchor);
            let mut rows: Vec<usize> = want.iter().map(|c| c.0).collect();
            rows.dedup();
            assert_eq!(a.rows(), rows);
            let cols: BTreeSet<usize> = want.iter().map(|c| c.1).collect();
            assert_eq!(a.columns(), cols.into_iter().collect::<Vec<_>>());
            for r in 0..9 {
                assert_eq!(a.has_row(r), rows.contains(&r));
                for c in 0..7 {
                    assert_eq!(a.contains((r, c)), b.cells.contains(&(r, c)));
                }
            }
        }
    }
}

#[test]
fn selecionar_tudo_em_um_milhao_por_cinquenta_e_um_bloco() {
    let mut s = Selection::default();
    s.select_all(1_000_000, 50);
    assert_eq!(s.blocks().len(), 1);
    assert_eq!(s.len(), 50_000_000);
    assert!(s.contains((999_999, 49)) && s.has_row(500_000));
    // Tirar uma célula do meio quebra em no máximo quatro pedaços.
    s.click((500_000, 25), Mode::Toggle);
    assert!(s.blocks().len() <= 4);
    assert_eq!(s.len(), 50_000_000 - 1);
    assert!(!s.contains((500_000, 25)));
}

#[test]
fn clique_na_coluna_escolhe_a_coluna_inteira() {
    let mut s = Selection::default();
    s.click_column(1, 4, Mode::Replace);
    assert_eq!(s.cells().collect::<Vec<_>>(), [(0, 1), (1, 1), (2, 1), (3, 1)]);
    s.click_column(3, 4, Mode::Extend);
    assert_eq!(s.columns(), [1, 2, 3]);
    s.click_column(2, 4, Mode::Toggle);
    assert_eq!(s.columns(), [1, 3]);
    assert_eq!(s.focus, None);
}

#[test]
fn arrastar_escolhe_o_retangulo_desde_a_ancora() {
    let mut s = Selection::default();
    s.click((2, 2), Mode::Replace);
    assert!(s.drag_to((4, 3)));
    assert_eq!(s.len(), 6);
    assert_eq!(s.focus, Some((4, 3)));
    assert!(s.drag_to((1, 1)));
    assert_eq!(s.rows(), [1, 2]);
    assert_eq!(s.columns(), [1, 2]);
    assert!(!s.drag_to((1, 1)), "sem mudança");
}

fn ev(key: Key, mods: Modifiers) -> KeyEvent {
    KeyEvent::new(key, mods)
}

#[test]
fn teclado_move_e_estende_pela_ancora() {
    let mut st = DataGridState::new();
    let none = Modifiers::default();
    let shift = Modifiers { shift: true, ..none };
    st.selection.click((5, 2), Mode::Replace);
    assert_eq!(st.key(&ev(Key::Down, none), 100, 5, 10), GridKey::Moved((6, 2)));
    assert_eq!(st.key(&ev(Key::Right, shift), 100, 5, 10), GridKey::Moved((6, 3)));
    assert_eq!(st.key(&ev(Key::Down, shift), 100, 5, 10), GridKey::Moved((7, 3)));
    assert_eq!(st.selection.len(), 4, "bloco (6,2)-(7,3)");
    assert_eq!(st.key(&ev(Key::PageDown, none), 100, 5, 10), GridKey::Moved((17, 3)));
    assert_eq!(st.selection.len(), 1);
    assert_eq!(st.key(&ev(Key::End, none), 100, 5, 10), GridKey::Moved((17, 4)));
    assert_eq!(st.key(&ev(Key::Home, none), 100, 5, 10), GridKey::Moved((17, 0)));
    let cmd = Modifiers::platform_command();
    assert_eq!(st.key(&ev(Key::End, cmd), 100, 5, 10), GridKey::Moved((99, 4)));
    assert_eq!(st.key(&ev(Key::Down, none), 100, 5, 10), GridKey::Moved((99, 4)), "preso no fim");
    assert_eq!(st.key(&ev(Key::Home, cmd), 100, 5, 10), GridKey::Moved((0, 0)));
    assert_eq!(st.key(&ev(Key::PageUp, none), 100, 5, 10), GridKey::Moved((0, 0)));
    assert_eq!(st.key(&ev(Key::Char('a'), cmd), 100, 5, 10), GridKey::SelectAll);
    assert_eq!(st.selection.len(), 500);
    assert_eq!(st.key(&ev(Key::Char('c'), cmd), 100, 5, 10), GridKey::Copy);
}

#[test]
fn enter_e_f2_pedem_edicao_e_teclas_param_durante_a_edicao() {
    let mut st = DataGridState::new();
    let none = Modifiers::default();
    assert_eq!(st.key(&ev(Key::Enter, none), 10, 3, 5), GridKey::Ignored, "sem célula ativa");
    st.selection.click((1, 1), Mode::Replace);
    assert_eq!(st.key(&ev(Key::F(2), none), 10, 3, 5), GridKey::Edit((1, 1)));
    st.begin_edit((1, 1), "x");
    assert_eq!(st.key(&ev(Key::Down, none), 10, 3, 5), GridKey::Ignored);
    assert_eq!(st.end_edit(), Some(((1, 1), "x".to_owned())));
}

#[test]
fn ordenacao_cicla_asc_desc_nenhuma() {
    let mut st = DataGridState::new();
    assert_eq!(st.cycle_sort(2), Some((2, SortDir::Asc)));
    assert_eq!(st.cycle_sort(2), Some((2, SortDir::Desc)));
    assert_eq!(st.cycle_sort(2), None);
    st.cycle_sort(1);
    assert_eq!(st.cycle_sort(3), Some((3, SortDir::Asc)));
}

#[test]
fn flash_some_em_600_ms() {
    let mut st = DataGridState::new();
    let t0 = std::time::Instant::now();
    st.flash_row(4, t0);
    assert_eq!(st.flash(4, t0), Some(1.0));
    let k = st.flash(4, t0 + std::time::Duration::from_millis(300)).unwrap();
    assert!((k - 0.5).abs() < 0.01);
    assert_eq!(st.flash(4, t0 + FLASH), None);
    assert_eq!(st.flash(3, t0), None);
}

#[test]
fn larguras_padrao_e_ajuste() {
    assert_eq!(default_width("id", []), 72.0);
    assert!((default_width("nome", ["um texto de vinte ch"]) - (20.0 * 7.6 + 28.0)).abs() < 0.01);
    assert_eq!(default_width("x", ["a".repeat(200).as_str()]), FIT_MAX);
    assert_eq!(fit_width(10.0, 10.0), FIT_MIN);
    assert_eq!(fit_width(1000.0, 10.0), FIT_MAX);
    let mut st = DataGridState::new();
    st.set_width(1, 200.0, &[80.0, 90.0, 100.0]);
    assert_eq!(st.widths(), [80.0, 200.0, 100.0]);
}

#[test]
fn rolagem_para_mostrar_a_celula() {
    let cols = crate::components::list::Axis1D::from_sizes(&[100.0; 10], 0.0);
    let view = size(300.0, 280.0);
    assert_eq!(scroll_target((0, 0), Point::default(), view, &cols, 28.0), None);
    assert_eq!(scroll_target((10, 0), Point::default(), view, &cols, 28.0), Some(Point { x: 0.0, y: 28.0 }));
    assert_eq!(scroll_target((0, 5), Point::default(), view, &cols, 28.0), Some(Point { x: 300.0, y: 0.0 }));
    assert_eq!(scroll_target((2, 0), Point { x: 0.0, y: 200.0 }, view, &cols, 28.0), Some(Point { x: 0.0, y: 56.0 }));
}

// ---- cópia: portado de violet/src/ui/results.rs:1493-1522 ----

/// Os dados do `sample()` do Violet, com as edições por cima.
fn shown<'a>(edits: &'a [((usize, usize), &'a str)], (row, col): CellPos) -> Option<&'a str> {
    const ROWS: [[Option<&str>; 3]; 3] = [[Some("a0"), Some("b0"), Some("c0")], [Some("a1"), None, Some("c1")], [Some("a2"), Some("b2"), Some("c2")]];
    match edits.iter().find(|(c, _)| *c == (row, col)) {
        Some((_, s)) => Some(s),
        None => ROWS[row][col],
    }
}

const HEADERS: [&str; 3] = ["a", "b", "c"];

#[test]
fn copies_what_is_picked() {
    let mut edits = Vec::new();
    let mut selected = Selection::default();
    selected.click((0, 1), Mode::Replace);
    assert_eq!(selected.to_delimited('\t', None, |c| shown(&edits, c)), "b0");
    selected.click((1, 2), Mode::Extend);
    assert_eq!(selected.to_delimited('\t', None, |c| shown(&edits, c)), "b0\tc0\n\tc1");
    selected.click((2, 0), Mode::Toggle);
    edits.push(((2, 0), "new"));
    assert_eq!(selected.to_delimited('\t', Some(&HEADERS), |c| shown(&edits, c)), "a\tb\tc\n\tb0\tc0\n\t\tc1\nnew\t\t");
}

#[test]
fn copies_whole_rows() {
    let edits = Vec::new();
    assert_eq!(rows_to_delimited(&[0, 2], 3, '\t', None, |c| shown(&edits, c)), "a0\tb0\tc0\na2\tb2\tc2");
    assert_eq!(rows_to_delimited(&[1], 3, '\t', Some(&HEADERS), |c| shown(&edits, c)), "a\tb\tc\na1\t\tc1");
}

#[test]
fn campos_com_separador_vao_entre_aspas() {
    let mut s = Selection::default();
    s.click((0, 0), Mode::Replace);
    s.click((0, 1), Mode::AddExtend);
    assert_eq!(s.to_delimited(',', None, |(_, c)| Some(if c == 0 { "a,b" } else { "diz \"oi\"" })), "\"a,b\",\"diz \"\"oi\"\"\"");
}

// ---- render ----

struct G {
    grid: DataGridState,
    edits: Vec<(CellPos, String)>,
    reached: usize,
    menu: Option<usize>,
    order: RowOrder,
    active: Vec<Option<usize>>,
}

fn grid_view(v: &G, cx: &mut RenderCx<'_, G>, rows: usize, cols: usize) -> Element<G> {
    let columns = (0..cols).map(|c| GridColumn::new(format!("c{c}")).width(100.0)).collect();
    let g = DataGrid::new("g", &v.grid, |v: &mut G| &mut v.grid, columns, rows, |r, c| CellContent::text(format!("{r}:{c}")))
        .cell_text(|_, (r, c)| Some(format!("{r}:{c}")))
        .editable(|_, _| true)
        .on_edit(|v: &mut G, cell, s, _| v.edits.push((cell, s)))
        .on_reach_end(|v: &mut G, _| v.reached += 1)
        .on_context_menu(|v: &mut G, s, _, _| v.menu = Some(s.len()))
        .row_order(&v.order)
        .default_copy(true)
        .on_select(|v: &mut G, s, _| v.active.push(s.active_row()))
        .render(cx);
    div().w(800.0).h(600.0).child(g)
}

fn frame(tree: &mut Tree<G>, v: &G, anim: &mut Animator, rows: usize, cols: usize) {
    let theme = Theme::dark();
    anim.begin();
    let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Stats::default(), anim);
    cx.load_tree_state(tree, size(800.0, 600.0));
    let root = grid_view(v, &mut cx, rows, cols);
    drop(cx);
    anim.end();
    tree.rebuild(root, &TextStyle::default(), size(800.0, 600.0), &mut FakeMeasurer);
}

fn grid() -> G {
    G { grid: DataGridState::new(), edits: Vec::new(), reached: 0, menu: None, order: RowOrder::default(), active: Vec::new() }
}

fn text_nodes(tree: &Tree<G>) -> usize {
    tree.len()
}

#[test]
fn so_constroi_as_celulas_visiveis_em_um_milhao_por_cinquenta() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let v = grid();
    frame(&mut tree, &v, &mut anim, 1_000_000, 50);
    frame(&mut tree, &v, &mut anim, 1_000_000, 50);
    let n = text_nodes(&tree);
    // ~20 linhas × ~8 colunas (+ folga) e o cabeçalho; nunca perto de 50M.
    assert!(n < 1500, "{n} nós");
    let body = DataGrid::<G>::body_id("g");
    tree.scroll_to_xy(body, Point { x: 2000.0, y: 28.0 * 500_000.0 });
    frame(&mut tree, &v, &mut anim, 1_000_000, 50);
    assert!(text_nodes(&tree) < 1500);
    assert_eq!(v.reached, 0);
}

#[test]
fn clique_escolhe_a_celula_sob_o_ponteiro_mesmo_rolado() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = grid();
    frame(&mut tree, &v, &mut anim, 1000, 20);
    frame(&mut tree, &v, &mut anim, 1000, 20);
    let body = DataGrid::<G>::body_id("g");
    let b = tree.rect(tree.find(body).expect("corpo"));
    tree.scroll_to_xy(body, Point { x: 250.0, y: 28.0 * 100.0 });
    frame(&mut tree, &v, &mut anim, 1000, 20);
    // 10 px dentro do corpo: coluna (250 + 10) / 100 = 2, linha 100.
    let p = Point { x: b.origin.x + 10.0, y: b.origin.y + 10.0 };
    let mut cx = EventCx::default();
    tree.mouse_down(p, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    tree.mouse_up(p, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.grid.selection.focus, Some((100, 2)));
    // Botão direito fora da seleção troca a seleção antes do menu.
    let q = Point { x: p.x + 100.0, y: p.y + 28.0 };
    tree.mouse_down(q, MouseButton::Right, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.grid.selection.focus, Some((101, 3)));
    assert_eq!(v.menu, Some(1));
}

/// Área de transferência em memória.
#[derive(Clone, Default)]
struct MemClip(std::rc::Rc<std::cell::RefCell<String>>);

impl crate::text_input::Clipboard for MemClip {
    fn set_text(&mut self, text: &str) {
        *self.0.borrow_mut() = text.to_owned();
    }

    fn get_text(&mut self) -> Option<String> {
        Some(self.0.borrow().clone())
    }
}

#[test]
fn com_ordem_a_edicao_e_a_copia_falam_em_linhas_de_origem() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = grid();
    v.order = vec![2, 0, 1].into();
    v.grid.selection.click((0, 1), Mode::Replace);
    frame(&mut tree, &v, &mut anim, 3, 3);
    frame(&mut tree, &v, &mut anim, 3, 3);
    tree.focus(crate::ElementId::from("g"));
    let clip = MemClip::default();
    {
        use crate::cx::services::{install, Services};
        let _g = install(std::rc::Rc::new(Services::new(FakeMeasurer, "Inter").with_clipboard(clip.clone())));
        tree.key_down(&KeyEvent::new(Key::Char('c'), Modifiers::platform_command()), &mut v, &mut EventCx::default());
    }
    assert_eq!(*clip.0.borrow(), "c1\n2:1");
    tree.key_down(&KeyEvent::new(Key::Enter, Modifiers::default()), &mut v, &mut EventCx::default());
    let e = v.grid.editing().expect("editando");
    assert_eq!((e.cell, e.input.text()), ((0, 1), "2:1"), "célula da tela, texto da origem");
    frame(&mut tree, &v, &mut anim, 3, 3);
    frame(&mut tree, &v, &mut anim, 3, 3);
    tree.key_down(&KeyEvent::new(Key::Tab, Modifiers::default()), &mut v, &mut EventCx::default());
    assert_eq!(v.edits, [((2, 1), "2:1".to_owned())]);
}

#[test]
fn reordenar_mantem_a_selecao_nos_mesmos_dados() {
    let (natural, desc) = (RowOrder::default(), RowOrder::from(vec![4, 3, 2, 1, 0]));
    let mut st = DataGridState::new();
    st.selection.click((0, 1), Mode::Replace);
    st.selection.click((1, 1), Mode::Extend);
    st.selection.click((4, 0), Mode::Toggle);
    st.begin_edit((4, 0), "x");
    assert!(st.reorder(&natural, &desc, 5));
    assert_eq!(st.selection.cells().collect::<Vec<_>>(), [(0, 0), (3, 1), (4, 1)]);
    assert_eq!(st.selection.focus, Some((0, 0)));
    assert_eq!(st.editing().map(|e| e.cell), Some((0, 0)));
    // E de volta. Uma linha que sai da tela sai da seleção.
    assert!(st.reorder(&desc, &natural, 4));
    assert_eq!(st.selection.cells().collect::<Vec<_>>(), [(0, 1), (1, 1)]);
    assert!(st.editing().is_none());
    // Metade de uma grade grande espalhada: sobra a célula ativa.
    let n = 20_000;
    let spread: Vec<usize> = (0..n).map(|i| if i % 2 == 0 { i / 2 } else { n / 2 + i / 2 }).collect();
    st.selection.click((3, 0), Mode::Replace);
    st.selection.click((n / 2 - 1, 0), Mode::Extend);
    assert!(!st.reorder(&natural, &spread.into(), n));
    assert_eq!(st.selection.len(), 1);
    st.selection.select_all(n, 2);
    assert!(st.reorder(&natural, &(0..n).rev().collect::<Vec<_>>().into(), n), "tudo continua um bloco");
    assert_eq!(st.selection.blocks().len(), 1);
}

#[test]
fn on_select_avisa_so_quando_a_selecao_muda() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = grid();
    frame(&mut tree, &v, &mut anim, 3, 3);
    frame(&mut tree, &v, &mut anim, 3, 3);
    let b = tree.rect(tree.find(DataGrid::<G>::body_id("g")).expect("corpo"));
    let p = Point { x: b.origin.x + 10.0, y: b.origin.y + 28.0 + 10.0 };
    let (mut cx, m) = (EventCx::default(), Modifiers::default());
    for _ in 0..2 {
        tree.mouse_down(p, MouseButton::Right, m, &mut v, &mut cx);
    }
    assert_eq!(v.active, [Some(1)], "de novo na mesma célula não avisa");
    tree.focus(crate::ElementId::from("g"));
    for k in [Key::Down, Key::Down, Key::Right] {
        tree.key_down(&KeyEvent::new(k, m), &mut v, &mut cx);
    }
    assert_eq!(v.active, [Some(1), Some(2), Some(2)], "preso no fim não avisa; mudar de coluna avisa");
    // Número da linha: escolhe a linha inteira.
    let q = Point { x: b.origin.x - 5.0, y: b.origin.y + 10.0 };
    tree.mouse_down(q, MouseButton::Left, m, &mut v, &mut cx);
    assert_eq!(v.active.last(), Some(&Some(0)));
}

#[test]
fn perto_do_fim_pede_mais_uma_vez_por_quantidade() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = grid();
    frame(&mut tree, &v, &mut anim, 5, 3);
    let mut cx = EventCx::default();
    for h in tree.take_visible() { h(&mut v, &mut cx); }
    assert_eq!(v.reached, 1);
    frame(&mut tree, &v, &mut anim, 5, 3);
    for h in tree.take_visible() { h(&mut v, &mut cx); }
    assert_eq!(v.reached, 1, "mesma quantidade não pede de novo");
}

#[test]
fn edicao_confirma_com_enter_e_tab_avanca() {
    let (mut tree, mut anim) = (Tree::new(), Animator::default());
    let mut v = grid();
    v.grid.selection.click((0, 0), Mode::Replace);
    frame(&mut tree, &v, &mut anim, 10, 3);
    frame(&mut tree, &v, &mut anim, 10, 3);
    let mut cx = EventCx::default();
    tree.focus(crate::ElementId::from("g"));
    tree.key_down(&KeyEvent::new(Key::Enter, Modifiers::default()), &mut v, &mut cx);
    assert_eq!(v.grid.editing().map(|e| e.cell), Some((0, 0)));
    frame(&mut tree, &v, &mut anim, 10, 3);
    frame(&mut tree, &v, &mut anim, 10, 3);
    tree.key_down(&KeyEvent::new(Key::Tab, Modifiers::default()), &mut v, &mut EventCx::default());
    assert_eq!(v.edits, [((0, 0), "0:0".to_owned())]);
    assert_eq!(v.grid.editing().map(|e| e.cell), Some((0, 1)));
    frame(&mut tree, &v, &mut anim, 10, 3);
    tree.key_down(&KeyEvent::new(Key::Escape, Modifiers::default()), &mut v, &mut EventCx::default());
    assert!(v.grid.editing().is_none());
    assert_eq!(v.edits.len(), 1, "Esc cancela");
}
