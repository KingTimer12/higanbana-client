//! SegmentedControl: escolha única em botões colados; o indicador desliza com mola
//! entre as opções, a partir das caixas medidas (`track_bounds`).
use super::style::disabled_look;
use crate::anim::Transition;
use crate::components::basic::{focus_ring, Component};
use crate::components::overlay::common::{sub, sub_i};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, text, Element, ElementId};
use crate::geometry::Rect;
use crate::input::Key;
use crate::style::Styled;
use std::borrow::Cow;
use std::rc::Rc;

type ChangeFn<V> = Rc<dyn Fn(&mut V, usize, &mut EventCx)>;

/// Mola do indicador.
pub const SEGMENT_SPRING: Transition = Transition::spring(380.0, 30.0);

/// Nova opção para a tecla `key` a partir de `cur` com `n` opções (`None` = tecla ignorada).
/// Esquerda/Direita andam e param nas pontas; Home/End vão às pontas.
pub fn segment_key(key: Key, cur: usize, n: usize) -> Option<usize> {
    if n == 0 {
        return None;
    }
    let cur = cur.min(n - 1);
    match key {
        Key::Left | Key::Up => Some(cur.saturating_sub(1)),
        Key::Right | Key::Down => Some((cur + 1).min(n - 1)),
        Key::Home => Some(0),
        Key::End => Some(n - 1),
        _ => None,
    }
}

/// Caixa do indicador: a da opção, relativa ao contêiner.
pub(crate) fn indicator_rect(container: Rect, option: Rect) -> Rect {
    Rect::new(option.origin.x - container.origin.x, option.origin.y - container.origin.y, option.size.width, option.size.height)
}

struct Segment {
    label: Cow<'static, str>,
    icon: Option<&'static str>,
}

/// `SegmentedControl::new("vista", v.vista).item("Lista").item("Grade").on_change(..)`.
pub struct SegmentedControl<V> {
    id: ElementId,
    selected: usize,
    items: Vec<Segment>,
    disabled: bool,
    full_width: bool,
    on_change: Option<ChangeFn<V>>,
}

impl<V: 'static> SegmentedControl<V> {
    pub fn new(id: impl Into<ElementId>, selected: usize) -> Self {
        Self { id: id.into(), selected, items: Vec::new(), disabled: false, full_width: false, on_change: None }
    }

    /// Por valor em vez de índice: cada opção é `(valor, rótulo)` e `on_change` recebe o valor,
    /// então nada quebra se a ordem mudar. `current` fora das opções = nenhuma marcada.
    ///
    /// ```ignore
    /// SegmentedControl::by_value("vista", &self.vista, [(Vista::Lista, "Lista"), (Vista::Grade, "Grade")], |v: &mut App, vista, cx| ..)
    /// ```
    pub fn by_value<T: Clone + PartialEq + 'static, S: Into<Cow<'static, str>>>(
        id: impl Into<ElementId>,
        current: &T,
        options: impl IntoIterator<Item = (T, S)>,
        on_change: impl Fn(&mut V, T, &mut EventCx) + 'static,
    ) -> Self {
        let (values, labels): (Vec<T>, Vec<S>) = options.into_iter().unzip();
        let selected = values.iter().position(|v| v == current).unwrap_or(usize::MAX);
        Self::new(id, selected).items(labels).on_change(move |v, i, cx| on_change(v, values[i].clone(), cx))
    }

    pub fn item(mut self, label: impl Into<Cow<'static, str>>) -> Self {
        self.items.push(Segment { label: label.into(), icon: None });
        self
    }

    pub fn items<S: Into<Cow<'static, str>>>(mut self, labels: impl IntoIterator<Item = S>) -> Self {
        self.items.extend(labels.into_iter().map(|l| Segment { label: l.into(), icon: None }));
        self
    }

    /// Opção com ícone Lucide antes do rótulo (rótulo vazio = só ícone).
    pub fn icon_item(mut self, icon: &'static str, label: impl Into<Cow<'static, str>>) -> Self {
        self.items.push(Segment { label: label.into(), icon: Some(icon) });
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    /// Ocupa a largura do pai, opções com a mesma largura.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn on_change(mut self, f: impl Fn(&mut V, usize, &mut EventCx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Id da opção `i`.
    pub fn option_id(id: impl Into<ElementId>, i: usize) -> ElementId {
        sub_i(id.into(), "opcao", i)
    }

    /// Id do indicador deslizante.
    pub fn indicator_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "indicador")
    }
}

impl<V: 'static> Component<V> for SegmentedControl<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let (id, n, sel) = (self.id, self.items.len(), self.selected);
        let ring = t.ring;
        let mut root = div()
            .track_focus(id)
            .track_bounds()
            .relative()
            .h(36.0)
            .p(3.0)
            .gap(2.0)
            .items_center()
            .rounded(t.radius)
            .bg(t.muted)
            .text_size(t.typography.sm)
            .when(self.full_width, |e| e.w_full())
            .when(cx.focus().visible, |e| e.focus(move |s| focus_ring(s, ring)));
        // Indicador atrás das opções: caixa da escolhida, com mola entre trocas.
        let target = cx.bounds(id).zip(cx.bounds(Self::option_id(id, sel.min(n.saturating_sub(1))))).map(|(c, o)| indicator_rect(c, o));
        match target.filter(|_| sel < n) {
            Some(r) => {
                let r = cx.animate_value(Self::indicator_id(id), r, SEGMENT_SPRING);
                let shadow = crate::color::rgba(0x0000_0026);
                root = root.child(
                    div()
                        .id(Self::indicator_id(id))
                        .absolute()
                        .left(r.origin.x)
                        .top(r.origin.y)
                        .w(r.size.width)
                        .h(r.size.height)
                        .rounded(t.radius - 3.0)
                        .bg(if t.dark { t.input } else { t.background })
                        .shadow(shadow, 2.0),
                );
            }
            // Primeiro frame: ainda sem caixas medidas.
            None if sel < n => cx.request_animation_frame(),
            None => {}
        }
        for (i, seg) in self.items.into_iter().enumerate() {
            let active = i == sel;
            let fg = if active { t.foreground } else { t.muted_foreground };
            let hover_fg = t.foreground;
            let change = self.on_change.clone();
            let mut opt = div()
                .id(Self::option_id(id, i))
                .track_bounds()
                .relative()
                .h_full()
                .px(12.0)
                .gap(6.0)
                .items_center()
                .justify_center()
                .text_color(fg)
                .font_weight(500)
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |s| s.text_color(hover_fg))
                .when(self.full_width, |e| e.flex_1())
                .on_click(move |v: &mut V, _, cx| {
                    if !active && let Some(f) = &change {
                        f(v, i, cx);
                    }
                    cx.notify();
                });
            if let Some(name) = seg.icon {
                opt = opt.child(crate::icon::icon(name).size(14.0).text_color(fg));
            }
            if !seg.label.is_empty() {
                opt = opt.child(text(seg.label));
            }
            root = root.child(opt);
        }
        let change = self.on_change;
        root = root.on_key_down(move |v: &mut V, ev, cx| {
            let Some(next) = segment_key(ev.key, sel, n) else { return };
            cx.stop_propagation();
            if next != sel && let Some(f) = &change {
                f(v, next, cx);
                cx.notify();
            }
        });
        disabled_look(root, self.disabled)
    }
}
