//! ColorSwatches: escolha de uma cor numa paleta pequena (etiqueta de conexão, de pasta...),
//! com a opção de não ter cor.
use super::segmented::segment_key;
use super::style::{disabled_look, ring, ChangeFn};
use crate::color::Color;
use crate::components::basic::Component;
use crate::components::overlay::common::sub_i;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, Element, ElementId};
use crate::input::Key;
use crate::style::Styled;
use std::rc::Rc;

/// Próxima amostra para a tecla: como `segment_key`, mas sem nada marcado começa na primeira.
pub(super) fn swatch_key(key: Key, cur: Option<usize>, n: usize) -> Option<usize> {
    let next = segment_key(key, cur.unwrap_or(0), n)?;
    Some(if cur.is_some() { next } else { 0 })
}

/// `ColorSwatches::new("cor", v.cor).none().colors(PALETA).on_change(|v, cor, cx| ..)`.
pub struct ColorSwatches<V> {
    id: ElementId,
    selected: Option<Color>,
    /// `None` = "sem cor".
    options: Vec<Option<Color>>,
    size: f32,
    disabled: bool,
    on_change: Option<ChangeFn<V, Option<Color>>>,
}

impl<V: 'static> ColorSwatches<V> {
    /// `selected` `None` = sem cor (marca a opção de `.none()`, se houver).
    pub fn new(id: impl Into<ElementId>, selected: Option<Color>) -> Self {
        Self { id: id.into(), selected, options: Vec::new(), size: 22.0, disabled: false, on_change: None }
    }

    /// Soma a opção "sem cor" (na ordem da chamada: antes de `.colors`, fica em primeiro).
    pub fn none(mut self) -> Self {
        self.options.push(None);
        self
    }

    /// Cores da paleta: `Color` ou `[u8; 3]`.
    pub fn colors<C: Into<Color>>(mut self, colors: impl IntoIterator<Item = C>) -> Self {
        self.options.extend(colors.into_iter().map(|c| Some(c.into())));
        self
    }

    /// Diâmetro de cada amostra em px (padrão 22).
    pub fn size(mut self, px: f32) -> Self {
        self.size = px;
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    /// Outra cor escolhida; `None` = "sem cor". `Color::to_rgb8` devolve os bytes para gravar.
    pub fn on_change(mut self, f: impl Fn(&mut V, Option<Color>, &mut EventCx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Id da amostra `i` (na ordem em que as opções foram somadas).
    pub fn swatch_id(id: impl Into<ElementId>, i: usize) -> ElementId {
        sub_i(id.into(), "amostra", i)
    }
}

impl<V: 'static> Component<V> for ColorSwatches<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let (id, size) = (self.id, self.size);
        let sel = self.options.iter().position(|o| *o == self.selected);
        let options: Rc<[Option<Color>]> = self.options.into();
        let (change, opts) = (self.on_change, options.clone());
        let pick: ChangeFn<V, usize> = Rc::new(move |v, i, cx| {
            if Some(i) != sel && let Some(f) = &change {
                f(v, opts[i], cx);
                cx.notify();
            }
        });
        let (keys, n) = (pick.clone(), options.len());
        let mut root = div()
            .track_focus(id)
            .flex_wrap()
            .items_center()
            .gap(8.0)
            .rounded(t.radius)
            .when(cx.focus().visible, |e| e.focus(ring(t.ring)))
            .on_key_down(move |v: &mut V, ev, cx| {
                if let Some(next) = swatch_key(ev.key, sel, n) {
                    keys(v, next, cx);
                    cx.stop_propagation();
                }
            });
        for (i, option) in options.iter().enumerate() {
            let pick = pick.clone();
            let (border, hover) = if sel == Some(i) { (t.foreground, t.foreground) } else { (t.border, t.muted_foreground) };
            let inner = match option {
                Some(c) => div().size(size - 8.0).rounded_full().bg(*c),
                None => crate::icon::icon("x").size(size - 10.0).text_color(t.muted_foreground),
            };
            root = root.child(
                div()
                    .id(Self::swatch_id(id, i))
                    .size(size)
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border(2.0, border)
                    .hover(move |s| s.border_color(hover))
                    .cursor_pointer()
                    .on_click(move |v: &mut V, _, cx| {
                        pick(v, i, cx);
                        cx.focus(id);
                    })
                    .child(inner),
            );
        }
        disabled_look(root, self.disabled)
    }
}
