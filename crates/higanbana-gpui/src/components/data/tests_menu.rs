//! Menu de contexto com alvo, cópia avançada, partes do cabeçalho e dica da célula.
use super::*;
use crate::components::basic::Component;
use crate::components::form::test_util::paint;
use crate::prelude::*;
use crate::testing::Headless;
use crate::{point, Modifiers, MouseButton, Point};
use std::borrow::Cow;

#[derive(Default)]
struct G {
    grid: DataGridState,
    /// `on_menu` ligado (senão só `on_context_menu`).
    target: bool,
    hits: Vec<GridTarget>,
    plain: usize,
    copies: Vec<&'static str>,
    tip: Option<&'static str>,
}

fn app() -> Headless<G> {
    Headless::with_render(600.0, 300.0, |v: &mut G, cx| {
        let cols = vec![
            GridColumn::new("id").width(100.0).detail("int4").icon("key-round"),
            GridColumn::new("nota").width(100.0),
        ];
        let tip = v.tip;
        let g = DataGrid::new("g", &v.grid, |v: &mut G| &mut v.grid, cols, 5, |r, c| match c {
            0 => CellContent::Custom(div()),
            _ if r == 0 => CellContent::text("a\nb"),
            _ => CellContent::text("curto"),
        })
        .cell_tooltip(move |_, c| tip.filter(|_| c == 0).map(Cow::Borrowed))
        .on_copy(|v: &mut G, _, _| v.copies.push("simples"))
        .on_context_menu(|v: &mut G, _, _, _| v.plain += 1);
        let g = if v.target { g.on_menu(|v: &mut G, at, _, _, _| v.hits.push(at)).on_copy_advanced(|v: &mut G, _, _| v.copies.push("avançada")) } else { g };
        let g = g.render(cx);
        div().size_full().child(g)
    })
}

fn body(app: &Headless<G>) -> Point {
    app.tree.rect(app.tree.find(DataGrid::<G>::body_id("g")).expect("corpo")).origin
}

fn has_text(app: &Headless<G>, s: &str) -> bool {
    paint(&app.tree).texts.iter().any(|x| x == s)
}

fn right_click(app: &mut Headless<G>, v: &mut G, p: Point) {
    app.dispatch(v, |t, v, cx| t.mouse_down(p, MouseButton::Right, Modifiers::default(), v, cx));
}

#[test]
fn menu_diz_se_foi_celula_linha_ou_cabecalho() {
    let (mut app, mut v) = (app(), G { target: true, ..G::default() });
    app.settle(&mut v);
    let b = body(&app);
    right_click(&mut app, &mut v, point(b.x + 110.0, b.y + 30.0));
    right_click(&mut app, &mut v, point(b.x - 5.0, b.y + 60.0));
    let before = v.grid.selection.clone();
    right_click(&mut app, &mut v, point(b.x + 150.0, b.y - 10.0));
    assert_eq!(v.hits, [GridTarget::Cell((1, 1)), GridTarget::Row(2), GridTarget::Header(1)]);
    assert_eq!(v.grid.selection, before, "o cabeçalho não mexe na seleção");
    assert_eq!(v.plain, 0, "on_menu vence");
}

#[test]
fn sem_on_menu_o_cabecalho_nao_abre_o_menu_antigo() {
    let (mut app, mut v) = (app(), G::default());
    app.settle(&mut v);
    let b = body(&app);
    right_click(&mut app, &mut v, point(b.x + 10.0, b.y + 30.0));
    right_click(&mut app, &mut v, point(b.x + 10.0, b.y - 10.0));
    assert_eq!(v.plain, 1);
}

#[test]
fn copia_com_shift_nao_e_a_copia_simples() {
    let (mut app, mut v) = (app(), G::default());
    app.update(&mut v, |_, cx| cx.focus("g"));
    assert!(!app.press(&mut v, "cmd-shift-c"), "sem quem trate, a tecla sobe");
    assert!(v.copies.is_empty());
    v.target = true;
    app.update(&mut v, |_, cx| cx.notify());
    app.press(&mut v, "cmd-shift-c");
    app.press(&mut v, "cmd-c");
    assert_eq!(v.copies, ["avançada", "simples"]);
}

#[test]
fn cabecalho_mostra_o_tipo_e_a_largura_inicial_conta_com_ele() {
    let (mut app, mut v) = (app(), G::default());
    app.settle(&mut v);
    assert!(has_text(&app, "int4"));
    let w = |c: GridColumn| columns::effective_widths(&[], &[c])[0];
    let plain = w(GridColumn::new("identificador"));
    assert!(w(GridColumn::new("identificador").detail("character varying")) > plain + 80.0);
    assert!(w(GridColumn::new("identificador").icon("key-round")) > plain);
}

#[test]
fn dica_de_varias_linhas_e_de_celula_custom() {
    let (mut app, mut v) = (app(), G { tip: Some("valor inteiro"), ..G::default() });
    app.settle(&mut v);
    let b = body(&app);
    let mut at = |app: &mut Headless<G>, v: &mut G, x: f32, y: f32| {
        let p = point(b.x + x, b.y + y);
        app.dispatch(v, |t, v, cx| t.pointer_move(p, Modifiers::default(), v, cx));
    };
    at(&mut app, &mut v, 10.0, 10.0);
    assert!(has_text(&app, "valor inteiro"));
    let shown = |app: &Headless<G>| app.tree.find(super::data_grid::sub("g".into(), "hover-cell")).is_some();
    at(&mut app, &mut v, 110.0, 10.0);
    assert!(shown(&app) && !has_text(&app, "valor inteiro"), "duas linhas curtas: a segunda está escondida");
    at(&mut app, &mut v, 110.0, 40.0);
    assert!(!shown(&app), "texto curto já aparece inteiro");
}
