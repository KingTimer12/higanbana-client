//! `DataGrid`: grade virtualizada nos dois eixos para resultados grandes (1M × 50).
//!
//! Layout: um `scroll_xy` com um espaçador do tamanho total e só as linhas × colunas
//! visíveis construídas, posicionadas em absoluto (linhas uniformes por `Axis1D`,
//! colunas por somas prefixas com busca binária). O cabeçalho e a coluna `#` ficam fora
//! da rolagem e são deslocados pelo offset lido no rebuild (`rerender_on_scroll`).
//!
//! Os handlers de ponteiro ficam no espaçador (um conjunto só, não um por célula): a
//! célula sai de `index_at` nos dois eixos. Em repouso nada é reconstruído; só o flash
//! de linha inserida, a seta de ordenação, a sombra do cabeçalho e o retângulo da célula
//! ativa pedem quadros, e só enquanto animam.
//!
//! A linha extra (`detail`) é irmã do corpo, por cima dele: não entra na rolagem horizontal nem
//! nos handlers de célula, e só devolve à grade a roda na vertical.
use crate::labels::labels;
use super::cells::{cell_tint, content as cell_content, row_tint, CellContent, CellStyle, RowStyle};
use super::columns::{self, Align, GridColumn, DRAG_MIN, FIT_SAMPLE};
use super::edit::{editor, CellText, EditHooks, Editable, Lens, OnEdit};
use super::grid_state::{DataGridState, GridKey, SortDir};
use super::row_order::RowOrder;
use super::rows::Rows;
use super::selection::{grid_clipboard, CellPos, Mode, Selection};
use crate::anim::Transition;
use crate::color::Color;
use crate::components::basic::{Component, Skeleton};
use crate::components::list::Axis1D;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, on_visible, overlay, scroll_xy, text, Anchor, Element, ElementId};
use crate::geometry::{point, Point, Rect, Size};
use crate::gfx::{CursorStyle, MouseButton};
use crate::icon::icon;
use crate::input::SCROLL_STEP;
use crate::style::Styled;
use std::cell::Cell;
use std::rc::Rc;

/// Altura padrão das linhas.
pub const ROW_H: f32 = 28.0;
/// Altura do cabeçalho.
pub const HEADER_H: f32 = 32.0;
/// Linhas de esqueleto no fim enquanto carrega.
const LOADING_ROWS: usize = 3;
/// Folga construída fora da tela, em telas (a rolagem reconstrói a cada evento).
const OVERSCAN: f32 = 0.25;
/// `on_reach_end` dispara a esta distância do fim.
const REACH_END: usize = 4;
/// Área de clique da borda de coluna.
const GRIP: f32 = 8.0;
/// Faixa que a linha extra deixa livre para a barra de rolagem.
const BAR: f32 = 10.0;
const CURSOR_MOVE: Transition = Transition::ms(90);
const SORT_TURN: Transition = Transition::ms(180);
const SHADOW: Transition = Transition::ms(150);

type OnSort<V> = Rc<dyn Fn(&mut V, Option<(usize, SortDir)>, &mut EventCx)>;
type OnCell<V> = Rc<dyn Fn(&mut V, CellPos, &mut EventCx)>;
pub(crate) type OnSelection<V> = Rc<dyn Fn(&mut V, &Selection, &mut EventCx)>;
type OnMenu<V> = Rc<dyn Fn(&mut V, &Selection, Point, &mut EventCx)>;
type OnEnd<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;

/// Id filho estável derivado de `id`.
pub(crate) fn sub(id: ElementId, part: &str) -> ElementId {
    ElementId(id.0.rotate_left(17) ^ ElementId::from(part).0)
}

fn sub_i(id: ElementId, part: &str, i: usize) -> ElementId {
    ElementId(id.0.rotate_left(17) ^ ElementId::from((part, i)).0)
}

/// Aplica `act` ao estado e avisa `on_select` se a seleção mudou.
pub(crate) fn select<V, R>(v: &mut V, lens: &Lens<V>, on_select: &Option<OnSelection<V>>, cx: &mut EventCx, act: impl FnOnce(&mut DataGridState) -> R) -> R {
    let s = lens(v);
    let Some(f) = on_select else { return act(s) };
    let before = s.selection.clone();
    let out = act(s);
    if s.selection != before {
        let now = s.selection.clone();
        f(v, &now, cx);
    }
    out
}

/// Grade de dados. `cell(row, col)` só é chamado para as células visíveis.
///
/// ```ignore
/// DataGrid::new("res", &self.grid, |v: &mut App| &mut v.grid, cols, n, |r, c| CellContent::text(dados[r][c].clone()))
///     .cell_text(|v: &App, (r, c)| Some(v.dados[r][c].clone()))
///     .editable(|_, _| true)
///     .on_edit(|v, (r, c), s, _| v.dados[r][c] = s)
///     .render(cx)
/// ```
pub struct DataGrid<'a, V> {
    id: ElementId,
    state: &'a DataGridState,
    lens: Lens<V>,
    columns: Vec<GridColumn>,
    rows: usize,
    cell: Box<dyn Fn(usize, usize) -> CellContent<V> + 'a>,
    order: RowOrder,
    row_style: Option<Box<dyn Fn(usize) -> RowStyle + 'a>>,
    cell_style: Option<Box<dyn Fn(usize, usize) -> CellStyle + 'a>>,
    row_height: f32,
    loading: bool,
    empty: Option<Element<V>>,
    detail: Option<(usize, f32, Element<V>)>,
    text: Option<CellText<V>>,
    editable: Option<Editable<V>>,
    on_sort: Option<OnSort<V>>,
    on_reach_end: Option<OnEnd<V>>,
    on_edit: Option<OnEdit<V>>,
    on_context_menu: Option<OnMenu<V>>,
    on_copy: Option<OnSelection<V>>,
    default_copy: Option<bool>,
    on_select: Option<OnSelection<V>>,
    on_follow: Option<OnCell<V>>,
}

impl<'a, V: 'static> DataGrid<'a, V> {
    /// `rows` linhas de `columns`; `cell(row, col)` dá o conteúdo de uma célula visível.
    pub fn new(
        id: impl Into<ElementId>,
        state: &'a DataGridState,
        lens: impl Fn(&mut V) -> &mut DataGridState + 'static,
        columns: Vec<GridColumn>,
        rows: usize,
        cell: impl Fn(usize, usize) -> CellContent<V> + 'a,
    ) -> Self {
        DataGrid {
            id: id.into(),
            state,
            lens: Rc::new(lens),
            columns,
            rows,
            cell: Box::new(cell),
            order: RowOrder::default(),
            row_style: None,
            cell_style: None,
            row_height: ROW_H,
            loading: false,
            empty: None,
            detail: None,
            text: None,
            editable: None,
            on_sort: None,
            on_reach_end: None,
            on_edit: None,
            on_context_menu: None,
            on_copy: None,
            default_copy: None,
            on_select: None,
            on_follow: None,
        }
    }

    pub fn row_height(mut self, h: f32) -> Self {
        self.row_height = h.max(8.0);
        self
    }

    /// Ordem das linhas: a linha `i` da tela mostra a linha `order[i]` da origem. Aceita
    /// `&[usize]`, `Vec<usize>`, `Rc<[usize]>` ou um [`RowOrder`] guardado (o mais barato).
    ///
    /// `cell`, estilos, `cell_text`, `editable`, `on_edit` e `on_follow` passam a falar em
    /// linhas da **origem**; `Selection` continua em linhas da **tela**. Para a seleção seguir
    /// os dados ao ordenar, chame `DataGridState::reorder`.
    pub fn row_order(mut self, order: impl Into<RowOrder>) -> Self {
        self.order = order.into();
        self
    }

    /// Tom de cada linha visível.
    pub fn row_style(mut self, f: impl Fn(usize) -> RowStyle + 'a) -> Self {
        self.row_style = Some(Box::new(f));
        self
    }

    /// Tom de cada célula visível.
    pub fn cell_style(mut self, f: impl Fn(usize, usize) -> CellStyle + 'a) -> Self {
        self.cell_style = Some(Box::new(f));
        self
    }

    /// Esqueleto no fim (mais linhas chegando).
    pub fn loading(mut self, on: bool) -> Self {
        self.loading = on;
        self
    }

    /// Conteúdo mostrado sem linhas (padrão: "Sem linhas").
    pub fn empty(mut self, e: impl Into<Element<V>>) -> Self {
        self.empty = Some(e.into());
        self
    }

    /// Abre `element` sob a linha `row` da **origem**, com `height` de altura; as linhas
    /// seguintes descem. Uma por grade (a última chamada vale). Segue a linha quando a ordem
    /// muda e some se ela não está na tela.
    ///
    /// Ocupa a largura visível, `#` inclusive, e não rola na horizontal. Não é linha: seleção,
    /// cópia, setas e `rows` não a veem. Os eventos são do elemento, menos a roda na vertical,
    /// que rola a grade. Só entra na árvore à vista: o que precisa durar mora na view.
    pub fn detail(mut self, row: usize, height: f32, element: impl Into<Element<V>>) -> Self {
        self.detail = Some((row, height, element.into()));
        self
    }

    /// Id da linha extra (`detail`).
    pub fn detail_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "detail")
    }

    /// Texto cru de uma célula, lido nos handlers: valor inicial da edição e amostra do
    /// auto-ajuste de largura.
    pub fn cell_text(mut self, f: impl Fn(&V, CellPos) -> Option<String> + 'static) -> Self {
        self.text = Some(Rc::new(f));
        self
    }

    /// Quais células podem ser editadas (duplo clique, Enter ou F2).
    pub fn editable(mut self, f: impl Fn(&V, CellPos) -> bool + 'static) -> Self {
        self.editable = Some(Rc::new(f));
        self
    }

    /// Clique no cabeçalho: nova ordenação (asc → desc → nenhuma).
    pub fn on_sort(mut self, f: impl Fn(&mut V, Option<(usize, SortDir)>, &mut EventCx) + 'static) -> Self {
        self.on_sort = Some(Rc::new(f));
        self
    }

    /// A 4 linhas do fim; uma vez por `rows` (pedir a próxima página).
    pub fn on_reach_end(mut self, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        self.on_reach_end = Some(Rc::new(f));
        self
    }

    /// Edição confirmada (Enter, Tab ou clique fora) com o texto novo.
    pub fn on_edit(mut self, f: impl Fn(&mut V, CellPos, String, &mut EventCx) + 'static) -> Self {
        self.on_edit = Some(Rc::new(f));
        self
    }

    /// Botão direito: a seleção (trocada antes se o clique caiu fora dela) e o ponto.
    pub fn on_context_menu(mut self, f: impl Fn(&mut V, &Selection, Point, &mut EventCx) + 'static) -> Self {
        self.on_context_menu = Some(Rc::new(f));
        self
    }

    /// Ctrl/⌘+C por conta do app (vence `default_copy`); [`grid_clipboard`] monta o item.
    pub fn on_copy(mut self, f: impl Fn(&mut V, &Selection, &mut EventCx) + 'static) -> Self {
        self.on_copy = Some(Rc::new(f));
        self
    }

    /// Ctrl/⌘+C copia a seleção como texto, TSV e HTML, com os valores de `cell_text` (sem
    /// ele não há o que copiar) e, com `headers`, os nomes das colunas. Para um item de menu
    /// "copiar com cabeçalho", use [`grid_clipboard`].
    pub fn default_copy(mut self, headers: bool) -> Self {
        self.default_copy = Some(headers);
        self
    }

    /// A seleção (e com ela a célula ou linha ativa) mudou por mouse ou teclado. Em linhas da
    /// tela; `Selection::active_row` dá a linha ativa e `RowOrder::source`, a de origem.
    pub fn on_select(mut self, f: impl Fn(&mut V, &Selection, &mut EventCx) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// `command()`+clique numa célula `CellContent::Link`.
    pub fn on_follow(mut self, f: impl Fn(&mut V, CellPos, &mut EventCx) + 'static) -> Self {
        self.on_follow = Some(Rc::new(f));
        self
    }

    /// Id do contêiner de rolagem (para `cx.scroll_to_xy`).
    pub fn body_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "body")
    }
}

/// Rolagem que deixa `cell` à vista, ou `None` se já está.
pub fn scroll_target(cell: CellPos, off: Point, view: Size, cols: &Axis1D, row_h: f32) -> Option<Point> {
    reveal(cell.1, cell.0 as f32 * row_h, row_h, off, view, cols)
}

/// `scroll_target` da coluna `col` numa linha de topo `y0`.
fn reveal(col: usize, y0: f32, row_h: f32, off: Point, view: Size, cols: &Axis1D) -> Option<Point> {
    let y1 = y0 + row_h;
    let (x0, x1) = (cols.offset(col), cols.offset(col) + cols.size(col));
    let fit = |o: f32, a: f32, b: f32, v: f32| if a < o { a } else if b > o + v { (b - v).min(a) } else { o };
    let to = point(fit(off.x, x0, x1, view.width), fit(off.y, y0, y1, view.height));
    (to != off).then_some(to)
}

impl<V: 'static> Component<V> for DataGrid<'_, V> {
    fn render(mut self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let (id, st, rh) = (self.id, self.state, self.row_height);
        let body_id = sub(id, "body");
        let n_cols = self.columns.len();
        let n_rows = self.rows;
        let widths: Rc<[f32]> = columns::effective_widths(st.widths(), &self.columns).into();
        let cols = columns::axis(&widths);
        let total_w = cols.total();
        let extra = if self.loading { LOADING_ROWS } else { 0 };
        // Linha extra: some com a linha dela fora dos dados ou da ordem.
        let detail = self.detail.take().and_then(|(src, h, e)| Some((self.order.screen(src).filter(|&r| r < n_rows)?, h, e)));
        let rows = Rows::new(n_rows + extra, rh, detail.as_ref().map(|d| (d.0, d.1)));
        let total_h = rows.total();
        let off = cx.scroll_offset_xy(body_id);
        let view = cx.scroll_view_size(body_id).unwrap_or_else(|| {
            let vp = cx.viewport();
            Size { width: vp.width, height: vp.height }
        });
        let rr = rows.visible(off.y, view.height, OVERSCAN);
        let cr = cols.visible_range(off.x, view.width, OVERSCAN);
        let page = ((view.height / rh).floor() as usize).max(1);
        let font = t.typography.sm;
        let digits = n_rows.max(1).to_string().len();
        let num_w = (cx.measure_text(&"0".repeat(digits), t.typography.xs, None).width + 20.0).max(36.0).ceil();
        let hooks = EditHooks { lens: self.lens.clone(), text: self.text.clone(), editable: self.editable.clone(), on_edit: self.on_edit.clone(), on_select: self.on_select.clone(), order: self.order.clone(), grid: id, rows: n_rows, cols: n_cols };
        let lens = self.lens.clone();
        let now = cx.now();
        let reduce = cx.reduce_motion();

        // ---- corpo: linhas × colunas visíveis ----
        let mut content = div().id(sub(id, "content")).relative().flex_shrink_0().w(total_w).h(total_h.max(view.height));
        let mut links: Vec<CellPos> = Vec::new();
        let mut flashing = false;
        let x0 = cols.offset(cr.start);
        let span = cols.offset(cr.end) - x0;
        for r in rr.start..rr.end.min(n_rows) {
            let src = self.order.source(r);
            let style = self.row_style.as_ref().map_or(RowStyle::Normal, |f| f(src));
            let mut row = div().absolute().top(rows.top(r)).left(x0).w(span).h(rh).flex_row();
            let mut bg = row_tint(style, t);
            if let Some(k) = st.flash(src, now).filter(|_| !reduce) {
                flashing = true;
                bg = Some(t.success.alpha(0.15 + 0.35 * k));
            }
            if let Some(c) = bg {
                row = row.bg(c);
            }
            if style == RowStyle::Deleted {
                row = row.opacity(0.6);
            }
            for c in cr.start..cr.end {
                let col = &self.columns[c];
                let cell = (r, c);
                let data = (self.cell)(src, c);
                let is_link = data.is_link();
                let link = is_link.then(|| {
                    links.push(cell);
                    let lid = sub_i(sub_i(id, "link", r), "c", c);
                    (lid, cx.is_hovered(lid))
                });
                let hover_text = (st.hover == Some(cell)).then(|| data.as_text().map(str::to_owned)).flatten();
                let mut el = div().w(widths[c]).h_full().flex_shrink_0().px(8.0).items_center().overflow_hidden().min_w(0.0);
                if col.align == Align::Right {
                    el = el.justify_end();
                }
                if let Some(ct) = self.cell_style.as_ref().and_then(|f| cell_tint(f(src, c), t)) {
                    el = el.bg(ct);
                }
                if st.selection.contains(cell) {
                    el = el.bg(t.primary.alpha(0.16));
                }
                el = el.child(cell_content(data, col.align, t, link));
                // Texto cortado: tooltip com o valor inteiro na célula sob o mouse.
                if let Some(s) = hover_text
                    && cx.measure_text(&s, font, None).width > widths[c] - 16.0
                {
                    let tid = sub(id, "hover-cell");
                    let tip = div().max_w(420.0).px(8.0).py(4.0).rounded(t.radius - 2.0).bg(t.popover).border(1.0, t.border).text_size(t.typography.xs).text_color(t.popover_foreground).child(text(s));
                    el = el.id(tid).child(overlay(Anchor::below(tid), tip));
                }
                row = row.child(el);
            }
            row = row.child(div().absolute().left(0.0).right(0.0).bottom(0.0).h(1.0).bg(t.border.alpha(0.6)));
            if style == RowStyle::Deleted {
                row = row.child(div().absolute().left(0.0).right(0.0).top(rh / 2.0).h(1.0).bg(t.foreground.alpha(0.6)));
            }
            content = content.child(row);
        }
        if flashing {
            cx.request_animation_frame();
        }
        // Esqueleto das linhas que estão chegando.
        if self.loading {
            for k in 0..LOADING_ROWS {
                let r = n_rows + k;
                if r < rr.start || r >= rr.end {
                    continue;
                }
                let sk = Skeleton::new(sub_i(id, "skeleton", k)).w(span.min(total_w) - 16.0).h(rh - 12.0).render(cx);
                content = content.child(div().absolute().top(rows.top(r) + 6.0).left(x0 + 8.0).child(sk));
            }
        }
        // Retângulo da célula ativa, animado entre células. O empurrão da linha extra fica fora da
        // animação: abrir, fechar ou mudar a altura dela move o retângulo junto com a linha.
        if let Some((fr, fc)) = st.selection.focus.filter(|&(r, c)| r < n_rows && c < n_cols) {
            let target = Rect::new(cols.offset(fc), fr as f32 * rh, widths[fc], rh);
            let r = cx.animate_value(sub(id, "cursor"), target, CURSOR_MOVE);
            content = content.child(div().absolute().left(r.origin.x).top(r.origin.y + rows.shift(fr)).w(r.size.width).h(r.size.height).border(1.5, t.primary).rounded(2.0));
        }
        // Próxima página: uma vez por quantidade de linhas.
        if let Some(f) = self.on_reach_end.clone()
            && n_rows > 0
            && rr.end + REACH_END >= n_rows
            && st.reached_end != Some(n_rows)
        {
            let l = lens.clone();
            content = content.child(on_visible(0.0, move |v: &mut V, cx| {
                let s = l(v);
                if s.reached_end != Some(n_rows) {
                    s.reached_end = Some(n_rows);
                    f(v, cx);
                }
            }));
        }
        let content = self.pointer(content, &cols, rows, n_rows, n_cols, links, hooks.clone());
        let mut body = scroll_xy(body_id).track_bounds().rerender_on_scroll().flex_1().h_full().min_w(0.0).child(content);
        if n_rows == 0 && !self.loading {
            let msg = self.empty.take().unwrap_or_else(|| text(labels().no_rows).text_color(t.muted_foreground));
            body = div().flex_1().h_full().items_center().justify_center().child(msg);
        }

        // ---- coluna `#`, deslocada pelo offset y ----
        let mut nums = div().absolute().left(0.0).top(-off.y).w(num_w).h(total_h);
        for r in rr.start..rr.end.min(n_rows) {
            let picked = st.selection.has_row(r);
            let color = if picked { t.foreground } else { t.muted_foreground };
            let mut cell = div().absolute().top(rows.top(r)).left(0.0).w(num_w).h(rh).px(8.0).items_center().justify_end().text_size(t.typography.xs).text_color(color).child(text((r + 1).to_string()));
            if picked {
                cell = cell.bg(t.primary.alpha(0.10));
            }
            nums = nums.child(cell);
        }
        let (ln, lm, os) = (lens.clone(), self.on_context_menu.clone(), self.on_select.clone());
        let nums = nums.on_mouse_down(move |v: &mut V, ev, cx| {
            let Some(r) = rows.at(ev.local.y).filter(|&r| r < n_rows) else { return };
            if ev.button == MouseButton::Right {
                if !ln(v).selection.has_row(r) {
                    select(v, &ln, &os, cx, |s| s.selection.click_row(r, n_cols, Mode::Replace));
                }
                if let Some(f) = &lm {
                    let sel = ln(v).selection.clone();
                    f(v, &sel, ev.position, cx);
                }
            } else {
                select(v, &ln, &os, cx, |s| s.selection.click_row(r, n_cols, Mode::from_modifiers(ev.mods)));
            }
            cx.focus(id);
            cx.notify();
        });
        let num_col = div().relative().w(num_w).h_full().flex_shrink_0().overflow_hidden().bg(t.muted.alpha(0.35)).child(nums);

        // ---- cabeçalho, deslocado pelo offset x ----
        let header = self.header(cx, &widths, &cols, cr.start, cr.end, off.x, n_rows, rr.start, hooks.text.clone());
        let corner = div().w(num_w).h_full().flex_shrink_0().items_center().justify_end().px(8.0).text_size(t.typography.xs).text_color(t.muted_foreground).child(text("#"));
        let head = div().h(HEADER_H).w_full().flex_row().flex_shrink_0().bg(t.muted.alpha(0.5)).child(corner).child(header);
        let shadow = cx.animate(sub(id, "shadow"), if off.y > 0.0 { 1.0 } else { 0.0 }, SHADOW);

        // ---- edição ----
        let edit = st.editing().and_then(|e| {
            let (r, c) = e.cell;
            let b = cx.bounds(body_id)?;
            let at = point(b.origin.x + cols.offset(c) - off.x, b.origin.y + rows.top(r) - off.y);
            editor(cx, st, &hooks, at, widths[c], rh)
        });

        // ---- linha extra ----
        let detail = detail.zip(rows.detail()).and_then(|((_, _, e), (top, h))| {
            let top = top - off.y;
            // Recortada no corpo; embaixo e à direita, livra as barras de rolagem.
            let (from, end) = (top.max(0.0), top + h);
            if end <= from || from >= view.height * (1.0 + OVERSCAN) {
                return None;
            }
            let max_y = (total_h - view.height).max(0.0);
            let right = if max_y > 0.0 { BAR } else { 0.0 };
            let bottom = if total_w > view.width { BAR } else { 0.0 };
            // Várias rodadas entre dois quadros se somam.
            let at = Cell::new(off.y);
            let l = lens.clone();
            let inner = div().absolute().left(0.0).right(0.0).top(top - from).h(h).flex_col().child(e);
            let outer = div()
                .id(sub(id, "detail"))
                .absolute()
                .left(0.0)
                .right(right)
                .top(from)
                .bottom(bottom)
                .max_h(end - from)
                .overflow_hidden()
                .bg(t.background)
                .on_wheel(move |_: &mut V, d, mods, cx| {
                    // Na horizontal (ou sem o que rolar), a roda é do conteúdo.
                    if max_y <= 0.0 || mods.shift || d.y.abs() <= d.x.abs() {
                        return;
                    }
                    at.set((at.get() - d.y * SCROLL_STEP).clamp(0.0, max_y));
                    cx.scroll_to(body_id, at.get());
                    cx.stop_propagation();
                })
                .on_key_down(move |v: &mut V, _, _| l(v).key_in_detail = true);
            Some(outer.child(inner))
        });

        // ---- teclado ----
        let (lk, copy, os) = (lens.clone(), self.on_copy.clone(), self.on_select.clone());
        let names: Option<Vec<_>> = self.default_copy.filter(|&h| h).map(|_| self.columns.iter().map(|c| c.name.clone()).collect());
        let copy_text = self.default_copy.and(self.text.clone());
        let hk = hooks.clone();
        let cols_k = cols.clone();
        let root = div()
            .track_focus(id)
            .relative()
            .size_full()
            .flex_col()
            .overflow_hidden()
            .bg(t.background)
            .text_size(font)
            .on_key_down(move |v: &mut V, ev, cx| {
                // Tecla de dentro da linha extra que ninguém lá tratou.
                if std::mem::take(&mut lk(v).key_in_detail) {
                    return;
                }
                match select(v, &lk, &os, cx, |s| s.key(ev, n_rows, n_cols, page)) {
                    GridKey::Ignored => {}
                    GridKey::Moved(cell) => {
                        if let Some(to) = reveal(cell.1, rows.top(cell.0), rh, off, view, &cols_k) {
                            cx.scroll_to_xy(body_id, to);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }
                    GridKey::SelectAll => {
                        cx.stop_propagation();
                        cx.notify();
                    }
                    GridKey::Copy => {
                        if let Some(f) = &copy {
                            let sel = lk(v).selection.clone();
                            f(v, &sel, cx);
                        } else if let Some(f) = &copy_text {
                            let sel = lk(v).selection.clone();
                            if !sel.is_empty() {
                                let names: Option<Vec<&str>> = names.as_ref().map(|n| n.iter().map(|s| s.as_ref()).collect());
                                let item = grid_clipboard(&sel, &hk.order, names.as_deref(), |c| f(v, c));
                                cx.clipboard_write(&item);
                            }
                        }
                        cx.stop_propagation();
                    }
                    GridKey::Edit(cell) => {
                        if hk.open(v, cell, cx) {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }
                }
            })
            .child(head)
            .child(div().relative().flex_1().min_h(0.0).w_full().flex_row().child(num_col).child(body).children(detail))
            .child(div().absolute().left(0.0).right(0.0).top(HEADER_H).h(1.0).bg(t.border).shadow(Color::BLACK.alpha(0.35 * shadow), 6.0));
        match edit {
            Some(e) => root.child(e),
            None => root,
        }
    }
}

impl<V: 'static> DataGrid<'_, V> {
    /// Handlers de ponteiro no espaçador: clique, arraste, botão direito, duplo clique
    /// (editar), `command()`+clique em link e a célula sob o mouse.
    #[allow(clippy::too_many_arguments)]
    fn pointer(&self, content: Element<V>, cols: &Axis1D, rows: Rows, n_rows: usize, n_cols: usize, links: Vec<CellPos>, hooks: EditHooks<V>) -> Element<V> {
        let id = self.id;
        let at = {
            let cols = cols.clone();
            Rc::new(move |p: Point| -> Option<CellPos> {
                if p.x < 0.0 {
                    return None;
                }
                let (r, c) = (rows.at(p.y)?, cols.index_at(p.x));
                (r < n_rows && c < n_cols).then_some((r, c))
            })
        };
        let (a1, a2) = (at.clone(), at);
        let (l1, l2, l3, l4) = (self.lens.clone(), self.lens.clone(), self.lens.clone(), self.lens.clone());
        let (menu, follow) = (self.on_context_menu.clone(), self.on_follow.clone());
        let (o1, o2, order) = (self.on_select.clone(), self.on_select.clone(), self.order.clone());
        let links: Rc<[CellPos]> = links.into();
        content
            .on_mouse_down(move |v: &mut V, ev, cx| {
                let Some(cell) = a1(ev.local) else { return };
                cx.focus(id);
                if ev.button == MouseButton::Right {
                    if !l1(v).selection.contains(cell) {
                        select(v, &l1, &o1, cx, |s| s.selection.click(cell, Mode::Replace));
                    }
                    if let Some(f) = &menu {
                        let sel = l1(v).selection.clone();
                        f(v, &sel, ev.position, cx);
                    }
                    cx.notify();
                    return;
                }
                if ev.button != MouseButton::Left {
                    return;
                }
                if ev.mods.command()
                    && links.contains(&cell)
                    && let Some(f) = &follow
                {
                    f(v, order.cell(cell), cx);
                    return;
                }
                l1(v).dragging = true;
                select(v, &l1, &o1, cx, |s| s.selection.click(cell, Mode::from_modifiers(ev.mods)));
                cx.notify();
            })
            .on_mouse_move(move |v: &mut V, ev, cx| {
                let cell = a2(ev.local);
                if ev.pressed && l2(v).dragging {
                    if let Some(cell) = cell
                        && select(v, &l2, &o2, cx, |s| s.selection.drag_to(cell))
                    {
                        cx.notify();
                    }
                    return;
                }
                let s = l2(v);
                if s.hover != cell {
                    s.hover = cell;
                    cx.notify();
                }
            })
            .on_mouse_up(move |v: &mut V, _, _| {
                l3(v).dragging = false;
            })
            .on_hover(move |v: &mut V, on, cx| {
                if !on && l4(v).hover.take().is_some() {
                    cx.notify();
                }
            })
            .on_double_click(move |v: &mut V, _, cx| {
                let Some(cell) = (hooks.lens)(v).selection.focus else { return };
                if hooks.open(v, cell, cx) {
                    cx.notify();
                }
            })
    }

    /// Cabeçalho: nomes, seta de ordenação girando e bordas arrastáveis (duplo clique
    /// ajusta a largura pela amostra).
    #[allow(clippy::too_many_arguments)]
    fn header(&self, cx: &mut RenderCx<'_, V>, widths: &Rc<[f32]>, cols: &Axis1D, c0: usize, c1: usize, off_x: f32, n_rows: usize, first_row: usize, text_fn: Option<CellText<V>>) -> Element<V> {
        let t = cx.theme();
        let id = self.id;
        let st = self.state;
        let mut inner = div().absolute().top(0.0).left(-off_x).w(cols.total()).h_full();
        for c in c0..c1 {
            let col = &self.columns[c];
            let x = cols.offset(c);
            let hid = sub_i(id, "head", c);
            let sorted = st.sort.filter(|s| s.0 == c).map(|s| s.1);
            let mut cell = div()
                .id(hid)
                .absolute()
                .left(x)
                .top(0.0)
                .w(widths[c])
                .h_full()
                .px(8.0)
                .gap(columns::HEAD_GAP)
                .flex_row()
                .items_center()
                .font_weight(600)
                .text_color(t.foreground)
                .overflow_hidden();
            if let Some(name) = col.icon {
                cell = cell.child(icon(name).size(columns::HEAD_ICON).text_color(col.icon_color.unwrap_or(t.primary)).flex_shrink_0());
            }
            cell = cell.child(text(col.name.clone()).line_clamp(1).min_w(0.0));
            if col.align == Align::Right {
                cell = cell.justify_end();
            }
            if let Some(dir) = sorted {
                // Seta girando 180° entre asc e desc.
                let turns = cx.animate(sub_i(id, "sort", c), if dir == SortDir::Desc { 0.5 } else { 0.0 }, SORT_TURN);
                cell = cell.child(icon("arrow-up").size(12.0).text_color(t.muted_foreground).rotate(turns));
            }
            if let Some(d) = &col.detail {
                // Encolhe muito antes do nome.
                let d = text(d.clone()).text_size(t.typography.xs).font_weight(400).text_color(t.muted_foreground).line_clamp(1).min_w(0.0);
                cell = cell.child(d.with(|s| s.flex_shrink = 1000.0));
            }
            let (l, f, sortable, os) = (self.lens.clone(), self.on_sort.clone(), col.sortable, self.on_select.clone());
            cell = cell.cursor_pointer().on_click(move |v: &mut V, ev, cx| {
                if !sortable || ev.mods.command() || ev.mods.shift {
                    select(v, &l, &os, cx, |s| s.selection.click_column(c, n_rows, Mode::from_modifiers(ev.mods)));
                } else {
                    let sort = l(v).cycle_sort(c);
                    if let Some(f) = &f {
                        f(v, sort, cx);
                    }
                }
                cx.notify();
            });
            inner = inner.child(cell);
        }
        // Bordas por cima das células do cabeçalho.
        let (font, small) = (t.typography.sm, t.typography.xs);
        for c in c0..c1 {
            let x = cols.offset(c) + widths[c];
            let (l1, l2, l3, l4) = (self.lens.clone(), self.lens.clone(), self.lens.clone(), self.lens.clone());
            let (w1, w2, w3) = (widths.clone(), widths.clone(), widths.clone());
            let col = self.columns[c].clone();
            let (tf, order) = (text_fn.clone(), self.order.clone());
            let grip = div()
                .id(sub_i(id, "grip", c))
                .absolute()
                .left(x - GRIP / 2.0)
                .top(0.0)
                .w(GRIP)
                .h_full()
                .cursor(CursorStyle::ResizeHorizontal)
                .child(div().absolute().left(GRIP / 2.0).top(6.0).bottom(6.0).w(1.0).bg(t.border))
                .on_mouse_down(move |v: &mut V, ev, cx| {
                    l1(v).resize = Some(super::grid_state::ResizeDrag { col: c, start_x: ev.position.x, start_w: w1[c] });
                    cx.notify();
                })
                .on_mouse_move(move |v: &mut V, ev, cx| {
                    let s = l2(v);
                    let Some(d) = s.resize.filter(|_| ev.pressed) else { return };
                    let w = (d.start_w + ev.position.x - d.start_x).max(DRAG_MIN);
                    s.set_width(d.col, w, &w2);
                    cx.notify();
                })
                .on_mouse_up(move |v: &mut V, _, cx| {
                    l3(v).resize = None;
                    cx.notify();
                })
                .on_double_click(move |v: &mut V, _, cx| {
                    let detail = col.detail.as_ref().map_or(0.0, |d| cx.measure_text(d, small, None).width);
                    let header = cx.measure_text(&col.name, font, None).width + col.extra_width(detail);
                    let mut widest: f32 = 0.0;
                    if let Some(f) = &tf {
                        for r in first_row..(first_row + FIT_SAMPLE).min(n_rows) {
                            if let Some(s) = f(v, order.cell((r, c))) {
                                let line = s.lines().next().unwrap_or_default();
                                widest = widest.max(cx.measure_text(line, font, None).width);
                            }
                        }
                    }
                    let w = columns::fit_width(widest, header);
                    let s = l4(v);
                    s.resize = None;
                    s.set_width(c, w, &w3);
                    cx.notify();
                });
            inner = inner.child(grip);
        }
        div().relative().flex_1().h_full().min_w(0.0).overflow_hidden().child(inner)
    }
}
