//! Tooltip (shadcn): balão pequeno em `primary` que aparece após um atraso de
//! hover (timer, sem polling) e some ao sair. Lado configurável.
use crate::components::basic::Component;
use super::common::{presence, sub, Lens};
use crate::cx::{RenderCx, TimerId};
use crate::element::{div, overlay, text, Anchor, AnchorAlign, Element, ElementId, Side};
use crate::style::Styled;
use std::borrow::Cow;
use std::rc::Rc;
use std::time::Duration;

/// Estado do tooltip na view: visível e o timer pendente do atraso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TooltipState {
    pub visible: bool,
    pub(crate) timer: Option<TimerId>,
}

/// Envolve `trigger` e mostra `label` depois de `delay` com o mouse em cima.
pub struct Tooltip<V> {
    id: ElementId,
    visible: bool,
    lens: Lens<V, TooltipState>,
    trigger: Element<V>,
    label: Cow<'static, str>,
    side: Side,
    delay: Duration,
    kit: bool,
    /// Atalho mostrado com `Kbd` à direita do texto.
    shortcut: Option<String>,
}

impl<V: 'static> Tooltip<V> {
    pub fn new(
        id: impl Into<ElementId>,
        state: &TooltipState,
        lens: impl Fn(&mut V) -> &mut TooltipState + 'static,
        trigger: impl Into<Element<V>>,
        label: impl Into<Cow<'static, str>>,
    ) -> Self {
        let (id, visible) = (id.into(), state.visible);
        Self { id, visible, lens: Rc::new(lens), trigger: trigger.into(), label: label.into(), side: Side::Top, delay: Duration::from_millis(500), kit: false, shortcut: None }
    }

    /// Lado do balão (padrão: em cima; vira se não couber).
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// Visual do gpui-kit: balão `popover` com borda e sombra, texto sm, embaixo.
    pub fn kit(mut self) -> Self {
        self.kit = true;
        self.side = Side::Bottom;
        self
    }

    /// Atraso até aparecer (padrão 500 ms).
    pub fn delay(mut self, d: Duration) -> Self {
        self.delay = d;
        self
    }

    /// Atalho (`"ctrl-b"`, mesmo formato de `Kbd::new`) mostrado com `Kbd` depois do texto.
    pub fn shortcut(mut self, stroke: impl Into<String>) -> Self {
        self.shortcut = Some(stroke.into());
        self
    }

}

impl<V: 'static> Component<V> for Tooltip<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = presence(cx, sub(self.id, "dica"), self.visible);
        let theme = cx.theme();
        let (lens, delay, id) = (self.lens, self.delay, self.id);
        let wrapper = div().id(id).on_hover(move |v: &mut V, on, cx| {
            let st = lens(v);
            if let Some(old) = st.timer.take() {
                cx.cancel_timer(old);
            }
            if on {
                let l = lens.clone();
                st.timer = Some(cx.spawn_timer(delay, move |v: &mut V, cx| {
                    let st = l(v);
                    st.timer = None;
                    st.visible = true;
                    cx.notify();
                }));
            } else if st.visible {
                st.visible = false;
                cx.notify();
            }
        });
        let wrapper = wrapper.child(self.trigger);
        if t <= 0.001 {
            return wrapper;
        }
        let mut bubble = div().id(sub(id, "balao")).items_center().gap(6.0).whitespace_nowrap().opacity(t).child(text(self.label));
        if let Some(k) = self.shortcut {
            bubble = bubble.child(crate::components::basic::Kbd::new(k).render(cx));
        }
        let bubble = if self.kit {
            bubble
                .px(8.0)
                .py(2.0)
                .rounded(theme.radius)
                .bg(theme.popover)
                .text_color(theme.popover_foreground)
                .border(1.0, theme.border)
                .shadow(crate::color::Color::BLACK.alpha(0.15), 8.0)
                .text_size(theme.typography.sm)
        } else {
            bubble
                .px(12.0)
                .py(6.0)
                .rounded(theme.radius - 2.0)
                .bg(theme.primary)
                .text_color(theme.primary_foreground)
                .text_size(theme.typography.xs)
        };
        let anchor = match self.side {
            Side::Top => Anchor::above(id),
            Side::Bottom => Anchor::below(id),
            Side::Left => Anchor::left_of(id),
            Side::Right => Anchor::right_of(id),
        };
        wrapper.child(overlay(anchor.align(AnchorAlign::Center), bubble).gap(4.0))
    }
}
