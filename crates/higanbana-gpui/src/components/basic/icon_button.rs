//! IconButton: botão quadrado só com ícone, `ghost` por padrão, com dica opcional que mostra o
//! atalho com `Kbd` e variante toggle (pressionado = fundo `accent`).
use super::variant_style::{variant_colors, VariantColors};
use super::{focus_ring, Component, HOVER_FADE};
use crate::components::overlay::{Tooltip, TooltipState};
use crate::components::{ComponentSize, Variant};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, ClickHandler, Element, ElementId, MouseEvent};
use crate::gfx::CursorStyle;
use crate::icon::icon;
use crate::style::Styled;
use crate::theme::Theme;
use std::borrow::Cow;
use std::rc::Rc;

type ToggleHandler<V> = Rc<dyn Fn(&mut V, bool, &mut EventCx)>;
type TipLens<V> = Rc<dyn Fn(&mut V) -> &mut TooltipState>;

struct Tip<V> {
    state: TooltipState,
    lens: TipLens<V>,
    label: Cow<'static, str>,
}

/// `IconButton::new("negrito", "bold").toggle(on).on_toggle(..).tooltip(&st, lens, "Negrito").shortcut("ctrl-b")`.
pub struct IconButton<V> {
    id: ElementId,
    icon: &'static str,
    variant: Variant,
    size: ComponentSize,
    pressed: Option<bool>,
    disabled: bool,
    on_click: Option<ClickHandler<V>>,
    on_toggle: Option<ToggleHandler<V>>,
    tip: Option<Tip<V>>,
    shortcut: Option<String>,
    glow: bool,
}

/// Cores do botão: as da variante; pressionado (toggle) fica em `accent` também em repouso.
pub fn icon_button_colors(theme: &Theme, variant: Variant, pressed: bool) -> VariantColors {
    let c = variant_colors(theme, variant);
    if pressed {
        VariantColors { bg: theme.accent, fg: theme.accent_foreground, hover_bg: theme.accent, hover_fg: theme.accent_foreground, ..c }
    } else {
        c
    }
}

/// Lado do quadrado e do ícone por tamanho.
pub fn icon_button_metrics(size: ComponentSize) -> (f32, f32) {
    let side = size.height();
    (side, if side <= 24.0 { 14.0 } else { 16.0 })
}

impl<V: 'static> IconButton<V> {
    pub fn new(id: impl Into<ElementId>, icon: &'static str) -> Self {
        Self {
            id: id.into(),
            icon,
            variant: Variant::Ghost,
            size: ComponentSize::Regular,
            pressed: None,
            disabled: false,
            on_click: None,
            on_toggle: None,
            tip: None,
            shortcut: None,
            glow: false,
        }
    }

    /// Variante do `Button` (padrão `Ghost`).
    pub fn variant(mut self, v: Variant) -> Self {
        self.variant = v;
        self
    }

    /// Atalho para `.variant(Variant::Ghost)`.
    pub fn ghost(self) -> Self {
        self.variant(Variant::Ghost)
    }

    /// Tamanho (padrão `Regular`, 32 px).
    pub fn size(mut self, s: ComponentSize) -> Self {
        self.size = s;
        self
    }

    /// Vira toggle: `pressed` desenha o fundo `accent`; o clique chama `on_toggle(!pressed)`.
    pub fn toggle(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(&mut V, bool, &mut EventCx) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_click(mut self, f: impl Fn(&mut V, &MouseEvent, &mut EventCx) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    /// Brilho de botão de execução (ver `Button::glow`): faixa de luz por shader e aura.
    pub fn glow(mut self, on: bool) -> Self {
        self.glow = on;
        self
    }

    /// Dica ao parar o mouse (um botão só com ícone precisa de nome).
    pub fn tooltip(
        mut self,
        state: &TooltipState,
        lens: impl Fn(&mut V) -> &mut TooltipState + 'static,
        label: impl Into<Cow<'static, str>>,
    ) -> Self {
        self.tip = Some(Tip { state: *state, lens: Rc::new(lens), label: label.into() });
        self
    }

    /// Atalho mostrado com `Kbd` na dica (`"ctrl-b"`). Só aparece com `.tooltip`.
    pub fn shortcut(mut self, stroke: impl Into<String>) -> Self {
        self.shortcut = Some(stroke.into());
        self
    }
}

impl<V: 'static> Component<V> for IconButton<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let theme = cx.theme();
        let pressed = self.pressed.unwrap_or(false);
        let c = icon_button_colors(theme, self.variant, pressed);
        let (side, glyph) = icon_button_metrics(self.size);
        let ring = theme.ring;
        let mut e = div()
            .track_focus(self.id)
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(side)
            .h(side)
            .rounded(theme.radius)
            .bg(c.bg)
            .border(1.0, c.border)
            .text_color(c.fg)
            .child(icon(self.icon).size(glyph));
        if self.disabled {
            e = e.opacity(0.5).cursor(CursorStyle::NotAllowed).disabled(true);
        } else {
            let (hb, hf) = (c.hover_bg, c.hover_fg);
            e = e.cursor_pointer().hover(move |s| s.bg(hb).text_color(hf)).hover_transition(HOVER_FADE);
            if cx.focus().visible {
                e = e.focus(move |s| focus_ring(s, ring));
            }
        }
        let mut e = super::glow::apply(e, theme, &c, self.glow, self.disabled, cx.reduce_motion());
        let (click, toggle) = (self.on_click, self.on_toggle);
        if click.is_some() || (toggle.is_some() && self.pressed.is_some()) {
            e = e.on_click(move |v: &mut V, ev, cx| {
                if let Some(f) = &click {
                    f(v, ev, cx);
                }
                if let Some(f) = &toggle {
                    f(v, !pressed, cx);
                }
            });
        }
        let Some(tip) = self.tip else { return e };
        let lens = tip.lens;
        let mut t = Tooltip::new(crate::components::overlay::common::sub(self.id, "dica"), &tip.state, move |v: &mut V| lens(v), e, tip.label).kit();
        if let Some(k) = self.shortcut {
            t = t.shortcut(k);
        }
        t.render(cx)
    }
}
