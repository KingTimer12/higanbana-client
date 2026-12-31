//! Splitter: painéis lado a lado (ou empilhados) separados por alças arrastáveis.
//!
//! A alça tem 8 px de área de clique e uma linha de 1 px (`border`) que acende com a cor de
//! `ring` no hover e no arraste (`line_color` e `active_line_color` trocam as duas). Duplo clique recolhe/restaura o painel recolhível
//! vizinho com mola. Em repouso nada anima; no arraste só a view é reconstruída.
use super::splitter_state::{layout, PanelSize, PanelSpec, SplitterState};
use crate::anim::Transition;
use crate::color::Color;
use crate::components::basic::Component;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, Element, ElementId, PointerEvent};
use crate::gfx::CursorStyle;
use crate::style::{pct, px, Styled};
use std::rc::Rc;

/// Área de clique da alça (px).
pub const HANDLE_HIT: f32 = 8.0;
/// Espessura da linha da alça (px).
pub const HANDLE_LINE: f32 = 1.0;
/// Mola de recolher/restaurar.
const COLLAPSE: Transition = Transition::spring(260.0, 26.0);
/// Fade da cor da linha.
const HIGHLIGHT: Transition = Transition::ms(120);

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut SplitterState>;
type OnResize<V> = Rc<dyn Fn(&mut V, &[f32], &mut EventCx)>;

fn sub_i(id: ElementId, part: &str, i: usize) -> ElementId {
    ElementId(id.0.rotate_left(17) ^ ElementId::from((part, i)).0)
}

/// Um painel do splitter: o conteúdo e suas restrições.
pub struct Panel<V> {
    el: Element<V>,
    spec: PanelSpec,
}

impl<V> Panel<V> {
    pub fn new(el: impl Into<Element<V>>) -> Self {
        Self { el: el.into(), spec: PanelSpec::default() }
    }

    /// Tamanho inicial (`PanelSize::Px` ou `PanelSize::Fraction`). Padrão: metade.
    pub fn size(mut self, size: PanelSize) -> Self {
        self.spec.size = size;
        self
    }

    pub fn min(mut self, px: f32) -> Self {
        self.spec.min = px.max(0.0);
        self
    }

    pub fn max(mut self, px: f32) -> Self {
        self.spec.max = px;
        self
    }

    /// Pode ser recolhido por duplo clique na alça ou `SplitterState::toggle`.
    pub fn collapsible(mut self) -> Self {
        self.spec.collapsible = true;
        self
    }

    /// Absorve a sobra quando o espaço muda (ex.: o painel principal).
    pub fn flex(mut self) -> Self {
        self.spec.flex = true;
        self
    }
}

/// Splitter com estado na view (`SplitterState`) e lente.
pub struct Splitter<V> {
    id: ElementId,
    vertical: bool,
    state: SplitterState,
    lens: Lens<V>,
    panels: Vec<Panel<V>>,
    line: Option<Color>,
    active_line: Option<Color>,
    on_resize: Option<OnResize<V>>,
    on_resize_end: Option<OnResize<V>>,
}

impl<V: 'static> Splitter<V> {
    /// Painéis lado a lado, alças verticais.
    pub fn horizontal(id: impl Into<ElementId>, state: &SplitterState, lens: impl Fn(&mut V) -> &mut SplitterState + 'static) -> Self {
        Self { id: id.into(), vertical: false, state: state.clone(), lens: Rc::new(lens), panels: Vec::new(), line: None, active_line: None, on_resize: None, on_resize_end: None }
    }

    /// Painéis empilhados, alças horizontais.
    pub fn vertical(id: impl Into<ElementId>, state: &SplitterState, lens: impl Fn(&mut V) -> &mut SplitterState + 'static) -> Self {
        Self { vertical: true, ..Self::horizontal(id, state, lens) }
    }

    pub fn panel(mut self, panel: Panel<V>) -> Self {
        self.panels.push(panel);
        self
    }

    /// Cor da linha em repouso (padrão: `border` do tema).
    pub fn line_color(mut self, c: Color) -> Self {
        self.line = Some(c);
        self
    }

    /// Cor da linha no hover e no arraste (padrão: `ring` do tema).
    pub fn active_line_color(mut self, c: Color) -> Self {
        self.active_line = Some(c);
        self
    }

    /// Tamanhos em px a cada movimento do arraste e ao recolher/restaurar. Para gravar em
    /// disco use `on_resize_end`.
    pub fn on_resize(mut self, f: impl Fn(&mut V, &[f32], &mut EventCx) + 'static) -> Self {
        self.on_resize = Some(Rc::new(f));
        self
    }

    /// Tamanhos finais em px, uma vez: ao soltar a alça (só se o arraste mudou algo) e no
    /// duplo clique que recolhe/restaura. Em frações: [`split_fractions`](super::split_fractions).
    pub fn on_resize_end(mut self, f: impl Fn(&mut V, &[f32], &mut EventCx) + 'static) -> Self {
        self.on_resize_end = Some(Rc::new(f));
        self
    }
}

impl<V: 'static> Component<V> for Splitter<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let (id, vertical, t) = (self.id, self.vertical, cx.theme());
        let mut state = self.state;
        let specs: Rc<[PanelSpec]> = self.panels.iter().map(|p| p.spec).collect();
        state.ensure(&specs);
        let n = specs.len();
        let total = cx
            .bounds(id)
            .map(|r| if vertical { r.size.height } else { r.size.width })
            .unwrap_or_else(|| if vertical { cx.viewport().height } else { cx.viewport().width });
        // Só painéis recolhíveis consultam o animador: em repouso nenhum quadro extra.
        let open: Vec<f32> = (0..n)
            .map(|i| {
                let target = if state.is_collapsed(i) { 0.0 } else { 1.0 };
                if specs[i].collapsible { cx.animate(sub_i(id, "open", i), target, COLLAPSE) } else { target }
            })
            .collect();
        let sizes = layout(total, &specs, &state.sizes, &open);
        let sum: f32 = sizes.iter().sum();
        let mut root = div().id(id).track_bounds().relative().size_full().overflow_hidden();
        root = if vertical { root.flex_col() } else { root.flex_row() };
        // Pesos de flex = tamanhos: o painel preenche certo mesmo se a caixa mudar antes
        // do próximo render.
        for (p, &s) in self.panels.into_iter().zip(&sizes) {
            let w = if sum > 0.0 { s } else { 1.0 };
            let cell = div().overflow_hidden().min_w(0.0).min_h(0.0).with(|st| {
                st.flex_grow = w;
                st.flex_shrink = 1.0;
                st.flex_basis = px(0.0);
            });
            let cell = if vertical { cell.w_full() } else { cell.h_full() };
            root = root.child(cell.when(w <= 0.0, |e| e.hidden()).child(p.el));
        }
        let (rest, lit) = (self.line.unwrap_or(t.border), self.active_line.unwrap_or(t.ring));
        let lens = self.lens;
        let (on_resize, on_end) = (self.on_resize, self.on_resize_end);
        let mut cum = 0.0;
        for i in 0..n.saturating_sub(1) {
            cum += sizes[i];
            let at = if sum > 0.0 { cum / sum * 100.0 } else { 0.0 };
            let hid = sub_i(id, "handle", i);
            let active = cx.is_hovered(hid) || state.dragging() == Some(i);
            let color = cx.animate_value(sub_i(id, "line", i), if active { lit } else { rest }, HIGHLIGHT);
            let axis = move |ev: &PointerEvent| if vertical { ev.position.y } else { ev.position.x };
            let line = div().absolute().bg(color);
            let off = (HANDLE_HIT - HANDLE_LINE) / 2.0;
            let line = if vertical { line.left(0.0).top(off).w_full().h(HANDLE_LINE) } else { line.top(0.0).left(off).h_full().w(HANDLE_LINE) };
            let handle = div().id(hid).absolute().child(line);
            let handle = if vertical {
                handle.left(0.0).w_full().h(HANDLE_HIT).top(pct(at)).mt(px(-HANDLE_HIT / 2.0)).cursor(CursorStyle::ResizeVertical)
            } else {
                handle.top(0.0).h_full().w(HANDLE_HIT).left(pct(at)).ml(px(-HANDLE_HIT / 2.0)).cursor(CursorStyle::ResizeHorizontal)
            };
            let (l1, l2, l3, l4) = (lens.clone(), lens.clone(), lens.clone(), lens.clone());
            let (s1, s2, s3, s4) = (specs.clone(), specs.clone(), specs.clone(), specs.clone());
            let (r1, r2) = (on_resize.clone(), on_resize.clone());
            let (e1, e2) = (on_end.clone(), on_end.clone());
            let handle = handle
                .on_hover(|_, _, cx| cx.notify())
                .on_mouse_down(move |v, ev, cx| {
                    l1(v).begin_drag(i, axis(ev), total, &s1);
                    cx.notify();
                })
                .on_mouse_move(move |v, ev, cx| {
                    if !ev.pressed {
                        return;
                    }
                    let st = l2(v);
                    if st.drag_to(axis(ev), total, &s2) {
                        let out = st.layout(total, &s2);
                        if let Some(f) = &r1 {
                            f(v, &out, cx);
                        }
                        cx.notify();
                    }
                })
                .on_mouse_up(move |v, _, cx| {
                    if let Some(out) = l3(v).finish_drag(total, &s4)
                        && let Some(f) = &e1
                    {
                        f(v, &out, cx);
                    }
                    cx.notify();
                })
                .on_double_click(move |v, _, cx| {
                    let st = l4(v);
                    let target = if s3[i].collapsible { i } else { i + 1 };
                    if st.toggle(target, &s3) {
                        let out = st.layout(total, &s3);
                        for f in [&r2, &e2].into_iter().flatten() {
                            f(v, &out, cx);
                        }
                        cx.notify();
                    }
                });
            root = root.child(handle);
        }
        root
    }
}
