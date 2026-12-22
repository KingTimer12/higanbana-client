//! Linha extra da DataGrid (`detail`), cabeçalho com ícone e detalhe, e os eventos entre os dois.
use super::*;
use crate::components::basic::Component;
use crate::prelude::*;
use crate::testing::Headless;
use crate::{point, Modifiers, MouseButton, Point, Rect};

const N: usize = 1000;

struct G {
    grid: DataGridState,
    order: RowOrder,
    rows: usize,
    open: Option<(usize, f32)>,
    clicks: usize,
    menus: usize,
}

fn setup(open: Option<(usize, f32)>) -> (Headless<G>, G) {
    let mut v = G { grid: DataGridState::new(), order: RowOrder::default(), rows: N, open, clicks: 0, menus: 0 };
    let mut h = Headless::with_render(640.0, 432.0, |v: &mut G, cx| {
        let cols = (0..20).map(|c| GridColumn::new(format!("c{c}")).width(100.0)).collect();
        let mut g = DataGrid::new("g", &v.grid, |v: &mut G| &mut v.grid, cols, v.rows, |r, c| CellContent::text(format!("{r}:{c}")))
            .row_order(&v.order)
            .editable(|_, _| true)
            .on_context_menu(|v: &mut G, _, _, _| v.menus += 1);
        if let Some((r, height)) = v.open {
            let wide = div().w(2000.0).h(20.0).flex_shrink_0();
            let body = div()
                .size_full()
                .flex_col()
                .child(div().id("botao").track_focus("botao").w(60.0).h(20.0).on_click(|v: &mut G, _, _| v.clicks += 1))
                .child(scroll_x("lado").w_full().h(20.0).child(wide));
            g = g.detail(r, height, body);
        }
        g.render(cx)
    });
    h.settle(&mut v);
    (h, v)
}

fn body() -> crate::ElementId {
    DataGrid::<G>::body_id("g")
}

fn detail(h: &Headless<G>) -> Option<Rect> {
    h.tree.find(DataGrid::<G>::detail_id("g")).map(|i| h.tree.rect(i))
}

/// Topo do texto `s` na tela, relativo ao corpo.
fn y_of(h: &Headless<G>, s: &str) -> Option<f32> {
    let top = h.tree.rect(h.tree.find(body()).unwrap()).origin.y;
    (0..h.tree.len()).find(|&i| h.tree.text_shown(i) == s).map(|i| {
        let r = h.tree.rect(i);
        r.origin.y + r.size.height / 2.0 - top - ROW_H / 2.0
    })
}

fn near(a: Option<f32>, b: f32) {
    assert!(a.is_some_and(|a| (a - b).abs() < 1.0), "{a:?} != {b}");
}

fn press(h: &mut Headless<G>, v: &mut G, p: Point, b: MouseButton) {
    let m = Modifiers::default();
    h.dispatch(v, |t, v, cx| t.pointer_move(p, m, v, cx));
    h.dispatch(v, |t, v, cx| t.mouse_down(p, b, m, v, cx));
    h.dispatch(v, |t, v, cx| t.mouse_up(p, b, m, v, cx));
}

fn wheel(h: &mut Headless<G>, v: &mut G, p: Point, dx: f32, dy: f32) {
    let m = Modifiers::default();
    h.dispatch(v, |t, v, cx| t.pointer_move(p, m, v, cx));
    h.dispatch(v, |t, v, cx| t.wheel(dx, dy, m, v, cx));
}

#[test]
fn empurra_as_linhas_e_ocupa_a_largura_da_grade() {
    let (h, _) = setup(Some((2, 100.0)));
    near(y_of(&h, "2:0"), 2.0 * ROW_H);
    near(y_of(&h, "3:0"), 3.0 * ROW_H + 100.0);
    near(y_of(&h, "4"), 3.0 * ROW_H + 100.0); // coluna `#`
    let r = detail(&h).unwrap();
    assert_eq!((r.origin.x, r.origin.y, r.size.height), (0.0, HEADER_H + 3.0 * ROW_H, 100.0));
    assert!(r.size.width >= 620.0, "a barra de rolagem fica livre: {}", r.size.width);
}

#[test]
fn segue_a_linha_na_ordem_e_some_fora_dela() {
    let (mut h, mut v) = setup(Some((2, 100.0)));
    v.order = vec![5, 4, 3, 2].into();
    v.rows = 4;
    h.frame(&mut v);
    assert_eq!(detail(&h).unwrap().origin.y, HEADER_H + 4.0 * ROW_H);
    v.order = vec![5, 4, 3].into();
    v.rows = 3;
    h.frame(&mut v);
    assert!(detail(&h).is_none(), "filtrada");
    v.order = RowOrder::default();
    v.rows = 2;
    h.frame(&mut v);
    assert!(detail(&h).is_none(), "fora dos dados");
    near(y_of(&h, "1:0"), ROW_H);
}

#[test]
fn eventos_de_dentro_nao_sao_da_grade() {
    let (mut h, mut v) = setup(Some((2, 100.0)));
    let y = HEADER_H + 3.0 * ROW_H;
    h.click(&mut v, "botao");
    assert_eq!((v.clicks, v.grid.selection.is_empty()), (1, true));
    press(&mut h, &mut v, point(300.0, y + 60.0), MouseButton::Left);
    press(&mut h, &mut v, point(300.0, y + 60.0), MouseButton::Right);
    press(&mut h, &mut v, point(5.0, y + 60.0), MouseButton::Left);
    assert_eq!((v.menus, v.grid.selection.is_empty(), v.grid.dragging), (0, true, false));
    // A linha de baixo continua no lugar certo para o clique.
    press(&mut h, &mut v, point(300.0, y + 100.0 + 5.0), MouseButton::Left);
    assert_eq!(v.grid.selection.focus.map(|c| c.0), Some(3));
    press(&mut h, &mut v, point(5.0, y + 100.0 + ROW_H + 5.0), MouseButton::Left);
    assert!(v.grid.selection.has_row(4));
}

#[test]
fn teclado_passa_por_cima_e_o_de_dentro_nao_mexe_na_grade() {
    let (mut h, mut v) = setup(Some((2, 100.0)));
    press(&mut h, &mut v, point(100.0, HEADER_H + 2.0 * ROW_H + 5.0), MouseButton::Left);
    h.press(&mut v, "down");
    let at = v.grid.selection.focus;
    assert_eq!(at.map(|c| c.0), Some(3));
    h.click(&mut v, "botao");
    h.press(&mut v, "down");
    assert_eq!(v.grid.selection.focus, at, "foco dentro da linha extra");
    assert!(!v.grid.key_in_detail);
    h.press(&mut v, "enter");
    assert!(v.grid.editing().is_none());
    assert_eq!(v.clicks, 2, "Enter é do botão");
    // Descer até o fim da vista rola contando a linha extra.
    press(&mut h, &mut v, point(100.0, HEADER_H + 5.0), MouseButton::Left);
    for _ in 0..14 {
        h.press(&mut v, "down");
    }
    let view = h.tree.rect(h.tree.find(body()).unwrap()).size.height;
    near(Some(h.tree.scroll_offset_xy(body()).y), 15.0 * ROW_H + 100.0 - view);
}

#[test]
fn roda_vertical_rola_a_grade_e_a_horizontal_fica_dentro() {
    let (mut h, mut v) = setup(Some((2, 100.0)));
    let p = point(300.0, HEADER_H + 3.0 * ROW_H + 30.0);
    wheel(&mut h, &mut v, p, -1.0, 0.0);
    assert_eq!((h.tree.scroll_offset("lado"), h.tree.scroll_offset_xy(body())), (48.0, point(0.0, 0.0)));
    let m = Modifiers::default();
    // Duas rodadas antes do próximo quadro se somam.
    h.dispatch(&mut v, |t, v, cx| {
        t.pointer_move(p, m, v, cx);
        t.wheel(0.0, -0.25, m, v, cx);
        cx.stop_propagation();
        t.wheel(0.0, -0.25, m, v, cx);
    });
    assert_eq!(h.tree.scroll_offset_xy(body()).y, 24.0);
    assert_eq!(detail(&h).unwrap().origin.y, HEADER_H + 3.0 * ROW_H - 24.0, "a vertical a leva");
    h.dispatch(&mut v, |t, _, _| t.scroll_to_xy(body(), point(300.0, 24.0)));
    assert_eq!(detail(&h).unwrap().origin.x, 0.0, "a horizontal não");
}

#[test]
fn mudar_a_altura_guarda_a_rolagem_e_fora_da_vista_nao_e_montada() {
    let (mut h, mut v) = setup(Some((2, 40.0)));
    h.dispatch(&mut v, |t, _, _| t.scroll_to_xy(body(), point(0.0, 70.0)));
    v.open = Some((2, 300.0));
    h.frame(&mut v);
    h.settle(&mut v);
    assert_eq!(h.tree.scroll_offset_xy(body()).y, 70.0);
    assert_eq!(detail(&h).unwrap().size.height, 300.0);
    // Rolada para trás do cabeçalho: cortada, nunca por cima dele.
    h.dispatch(&mut v, |t, _, _| t.scroll_to_xy(body(), point(0.0, 200.0)));
    let r = detail(&h).unwrap();
    assert_eq!((r.origin.y, r.size.height), (HEADER_H, 3.0 * ROW_H + 300.0 - 200.0));
    h.dispatch(&mut v, |t, _, _| t.scroll_to_xy(body(), point(0.0, 5000.0)));
    assert!(detail(&h).is_none());
    near(y_of(&h, "170:0"), 170.0 * ROW_H + 300.0 - 5000.0);
}

#[test]
fn cabecalho_com_icone_e_detalhe_alarga_o_padrao() {
    let plain = columns::effective_widths(&[], &[GridColumn::new("usuario")])[0];
    let full = GridColumn::new("usuario").icon("key").detail("integer");
    let w = columns::effective_widths(&[], std::slice::from_ref(&full))[0];
    assert!(w > plain + 40.0, "{plain} -> {w}");
    let grid = DataGridState::new();
    let mut h = Headless::with_render(400.0, 200.0, move |_: &mut DataGridState, cx| {
        DataGrid::new("g", &grid, |v: &mut DataGridState| v, vec![full.clone()], 1, |_, _| CellContent::text("1")).render(cx)
    });
    let mut v = DataGridState::new();
    h.settle(&mut v);
    let at = |s: &str| (0..h.tree.len()).find(|&i| h.tree.text_shown(i) == s).map(|i| h.tree.rect(i)).unwrap();
    let (name, kind) = (at("usuario"), at("integer"));
    assert!(kind.origin.x >= name.right() && kind.size.width > 0.0);
}

/// Reconstruir entre apertar e soltar com mais nós antes do botão não perde o clique.
#[test]
fn clique_sobrevive_a_arvore_que_cresce_antes_dele() {
    struct C(usize, usize);
    let mut v = C(0, 0);
    let mut h = Headless::with_render(200.0, 200.0, |v: &mut C, _| {
        let rows = div().absolute().children((0..v.0).map(|_| div()));
        div().size_full().child(rows).child(div().id("b").w(50.0).h(50.0).on_mouse_down(|v: &mut C, _, cx| {
            v.0 += 5;
            cx.notify();
        }).on_click(|v: &mut C, _, _| v.1 += 1))
    });
    h.settle(&mut v);
    h.click(&mut v, "b");
    assert_eq!((v.0, v.1), (5, 1));
}
