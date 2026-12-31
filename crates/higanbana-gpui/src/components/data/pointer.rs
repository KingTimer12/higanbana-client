//! Handlers de ponteiro da `DataGrid` e o menu de contexto com o alvo do clique.
use super::data_grid::{select, DataGrid, OnMenu, OnTargetMenu};
use super::edit::{EditHooks, Lens};
use super::rows::Rows;
use super::selection::{CellPos, Mode};
use crate::components::list::Axis1D;
use crate::cx::EventCx;
use crate::element::Element;
use crate::geometry::Point;
use crate::gfx::MouseButton;
use std::rc::Rc;

/// Onde o botão direito caiu na grade (linhas da tela; ver `RowOrder::source`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridTarget {
    Cell(CellPos),
    /// Número da linha (coluna `#`).
    Row(usize),
    /// Cabeçalho da coluna.
    Header(usize),
}

/// `on_menu` ou, sem ele, `on_context_menu`.
pub(super) struct Menu<V> {
    lens: Lens<V>,
    target: Option<OnTargetMenu<V>>,
    plain: Option<OnMenu<V>>,
}

impl<V: 'static> Menu<V> {
    pub fn open(&self, v: &mut V, at: GridTarget, p: Point, cx: &mut EventCx) {
        if let Some(f) = &self.target {
            let sel = (self.lens)(v).selection.clone();
            f(v, at, &sel, p, cx);
        } else if let Some(f) = self.plain.as_ref().filter(|_| !matches!(at, GridTarget::Header(_))) {
            let sel = (self.lens)(v).selection.clone();
            f(v, &sel, p, cx);
        }
    }

    /// O cabeçalho só tem menu com `on_menu`.
    pub fn on_header(&self) -> bool {
        self.target.is_some()
    }
}

impl<V: 'static> DataGrid<'_, V> {
    pub(super) fn menu(&self) -> Menu<V> {
        Menu { lens: self.lens.clone(), target: self.on_menu.clone(), plain: self.on_context_menu.clone() }
    }

    /// Handlers de ponteiro no espaçador: clique, arraste, botão direito, duplo clique
    /// (editar), `command()`+clique em link e a célula sob o mouse.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pointer(&self, content: Element<V>, cols: &Axis1D, rows: Rows, n_rows: usize, n_cols: usize, links: Vec<CellPos>, hooks: EditHooks<V>) -> Element<V> {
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
        let (menu, follow) = (self.menu(), self.on_follow.clone());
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
                    menu.open(v, GridTarget::Cell(cell), ev.position, cx);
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
}
