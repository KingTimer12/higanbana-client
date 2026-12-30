//! Cabeçalho da `DataGrid`: ícone, nome, tipo, seta de ordenação, menu e bordas arrastáveis.
use super::columns::{self, Align, DRAG_MIN, FIT_SAMPLE, HEADER_ICON};
use super::data_grid::{select, sub_i, DataGrid};
use super::edit::CellText;
use super::grid_state::{ResizeDrag, SortDir};
use super::pointer::GridTarget;
use super::selection::Mode;
use crate::anim::Transition;
use crate::components::list::Axis1D;
use crate::cx::RenderCx;
use crate::element::{div, text, Element};
use crate::gfx::{CursorStyle, MouseButton};
use crate::icon::icon;
use crate::style::Styled;
use std::rc::Rc;

/// Área de clique da borda de coluna.
const GRIP: f32 = 8.0;
const SORT_TURN: Transition = Transition::ms(180);

impl<V: 'static> DataGrid<'_, V> {
    /// Cabeçalho: nomes, seta de ordenação girando e bordas arrastáveis (duplo clique
    /// ajusta a largura pela amostra).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn header(&self, cx: &mut RenderCx<'_, V>, widths: &Rc<[f32]>, cols: &Axis1D, c0: usize, c1: usize, off_x: f32, n_rows: usize, first_row: usize, text_fn: Option<CellText<V>>) -> Element<V> {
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
                .gap(4.0)
                .flex_row()
                .items_center()
                .font_weight(600)
                .text_color(t.foreground)
                .overflow_hidden();
            if let Some(name) = col.icon {
                cell = cell.child(icon(name).size(HEADER_ICON).flex_shrink_0().text_color(col.icon_color.unwrap_or(t.muted_foreground)));
            }
            cell = cell.child(text(col.name.clone()).line_clamp(1).min_w(0.0));
            if let Some(d) = &col.detail {
                // Falta espaço: o detalhe some antes do nome.
                cell = cell.child(text(d.clone()).line_clamp(1).min_w(0.0).with(|s| s.flex_shrink = 1000.0).font_weight(400).text_size(t.typography.xs).text_color(t.muted_foreground));
            }
            if col.align == Align::Right {
                cell = cell.justify_end();
            }
            if let Some(dir) = sorted {
                // Seta girando 180° entre asc e desc.
                let turns = cx.animate(sub_i(id, "sort", c), if dir == SortDir::Desc { 0.5 } else { 0.0 }, SORT_TURN);
                cell = cell.child(icon("arrow-up").size(12.0).text_color(t.muted_foreground).rotate(turns));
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
            let menu = self.menu();
            if menu.on_header() {
                cell = cell.on_mouse_down(move |v: &mut V, ev, cx| {
                    if ev.button == MouseButton::Right {
                        menu.open(v, GridTarget::Header(c), ev.position, cx);
                        cx.notify();
                    }
                });
            }
            inner = inner.child(cell);
        }
        // Bordas por cima das células do cabeçalho.
        let font = t.typography.sm;
        for c in c0..c1 {
            let x = cols.offset(c) + widths[c];
            let (l1, l2, l3, l4) = (self.lens.clone(), self.lens.clone(), self.lens.clone(), self.lens.clone());
            let (w1, w2, w3) = (widths.clone(), widths.clone(), widths.clone());
            let (col, xs) = (self.columns[c].clone(), t.typography.xs);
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
                    l1(v).resize = Some(ResizeDrag { col: c, start_x: ev.position.x, start_w: w1[c] });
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
                    let header = col.header_width(|s, small| cx.measure_text(s, if small { xs } else { font }, None).width);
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
