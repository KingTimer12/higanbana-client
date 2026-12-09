//! EmptyState e Welcome: tela vazia com ícone, texto e ações; boas-vindas com cards de ação
//! (ícone SVG do registry) que sobem no hover e entram escalonados (`delay(i * 40)`).
//! Com `reduce_motion` o `Animator` entrega o alvo direto: nada desliza nem pisca.
use super::Component;
use crate::anim::Transition;
use crate::color::Color;
use crate::components::overlay::common::sub_i;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, text, ClickHandler, Element, ElementId, MouseEvent};
use crate::gfx::{Shader, ShaderParams};
use crate::icon::icon;
use crate::style::{GradientDir, LinearGradient, Styled};
use crate::theme::Theme;
use std::borrow::Cow;

/// Intervalo entre a entrada de um card e a do seguinte.
pub const STAGGER_MS: u64 = 40;

/// Transição de entrada do card `i`: 220 ms ease-out, começando `i * STAGGER_MS` depois.
pub fn entry_transition(i: usize) -> Transition {
    Transition::ms(220).delay(i as u64 * STAGGER_MS)
}

/// Elevação de um card com hover `t` (0..1): deslocamento em y (sobe) e desfoque da sombra.
pub fn card_lift(t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    (-2.0 * t, 2.0 + 10.0 * t)
}

/// Velocidade do deslize das manchas do fundo (rad/s do `time` do shader).
pub(super) const GRADIENT_SPEED: f32 = 0.25;

thread_local! {
    /// Traduzido uma vez por thread; `animated(true)` faz o laço repintar enquanto aparece.
    static GRADIENT: Option<Shader> = Shader::wgsl(include_str!("welcome_gradient.wgsl")).ok().map(|s| s.animated(true));
}

/// Como o fundo das boas-vindas é pintado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeBackdrop {
    /// Sem fundo próprio.
    None,
    /// Manchas animadas por shader.
    Shader,
    /// Gradiente linear estático do tema (sem a feature `shaders`, ou `reduce_motion`).
    Static,
}

/// Escolhe o fundo: nada sem `.gradient()`; estático com `reduce_motion` ou sem shader.
pub fn backdrop_for(enabled: bool, reduce_motion: bool, has_shader: bool) -> WelcomeBackdrop {
    if !enabled {
        WelcomeBackdrop::None
    } else if reduce_motion || !has_shader {
        WelcomeBackdrop::Static
    } else {
        WelcomeBackdrop::Shader
    }
}

/// Fallback estático: do `background` a um toque de `primary`, na diagonal.
pub fn static_gradient(t: &Theme) -> LinearGradient {
    LinearGradient::new(GradientDir::Down, vec![(0.0, t.background), (1.0, t.background.lerp(t.primary, 0.10))])
}

/// `params` do shader: fundo, duas manchas (`primary` e `accent`, alfa = intensidade) e velocidade.
pub fn gradient_params(t: &Theme) -> ShaderParams {
    let mut p: ShaderParams = [[0.0; 4]; 16];
    p[0] = t.background.into();
    p[1] = t.primary.alpha(0.22).into();
    p[2] = t.accent.alpha(0.30).into();
    p[3] = [GRADIENT_SPEED, 0.0, 0.0, 0.0];
    p
}

/// Estado vazio: `EmptyState::new("Nenhuma conexão").icon("inbox").description(..).action(btn)`.
pub struct EmptyState<V> {
    icon: Option<&'static str>,
    title: Cow<'static, str>,
    description: Option<Cow<'static, str>>,
    actions: Vec<Element<V>>,
}

impl<V> EmptyState<V> {
    pub fn new(title: impl Into<Cow<'static, str>>) -> Self {
        Self { icon: None, title: title.into(), description: None, actions: Vec::new() }
    }

    /// Ícone registrado (Lucide ou `IconSet` do app) num círculo `muted`.
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn description(mut self, d: impl Into<Cow<'static, str>>) -> Self {
        self.description = Some(d.into());
        self
    }

    /// Botão (ou outro elemento) na fileira de ações embaixo.
    pub fn action(mut self, el: impl Into<Element<V>>) -> Self {
        self.actions.push(el.into());
        self
    }
}

impl<V: 'static> Component<V> for EmptyState<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let badge = self.icon.map(|name| {
            div().w(48.0).h(48.0).rounded(24.0).bg(t.muted).text_color(t.muted_foreground).items_center().justify_center().child(icon(name).size(24.0))
        });
        let desc = self.description.map(|d| text(d).text_size(t.typography.sm).text_color(t.muted_foreground).max_w(360.0));
        let actions = (!self.actions.is_empty()).then(|| div().gap(8.0).items_center().justify_center().mt(8.0).children(self.actions));
        div()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(8.0)
            .p(24.0)
            .children(badge)
            .child(text(self.title).text_size(t.typography.lg).font_weight(600).text_color(t.foreground))
            .children(desc)
            .children(actions)
    }
}

/// Card de ação da tela de boas-vindas.
pub struct WelcomeCard<V> {
    icon: &'static str,
    title: Cow<'static, str>,
    description: Option<Cow<'static, str>>,
    on_click: Option<ClickHandler<V>>,
}

impl<V> WelcomeCard<V> {
    pub fn new(icon: &'static str, title: impl Into<Cow<'static, str>>) -> Self {
        Self { icon, title: title.into(), description: None, on_click: None }
    }

    pub fn description(mut self, d: impl Into<Cow<'static, str>>) -> Self {
        self.description = Some(d.into());
        self
    }

    pub fn on_click(mut self, f: impl Fn(&mut V, &MouseEvent, &mut EventCx) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

/// Boas-vindas: título, subtítulo e cards em grade que quebra linha.
pub struct Welcome<V> {
    id: ElementId,
    title: Cow<'static, str>,
    subtitle: Option<Cow<'static, str>>,
    cards: Vec<WelcomeCard<V>>,
    card_width: f32,
    gradient: bool,
}

impl<V> Welcome<V> {
    pub fn new(id: impl Into<ElementId>, title: impl Into<Cow<'static, str>>) -> Self {
        Self { id: id.into(), title: title.into(), subtitle: None, cards: Vec::new(), card_width: 220.0, gradient: false }
    }

    pub fn subtitle(mut self, s: impl Into<Cow<'static, str>>) -> Self {
        self.subtitle = Some(s.into());
        self
    }

    pub fn card(mut self, c: WelcomeCard<V>) -> Self {
        self.cards.push(c);
        self
    }

    /// Largura de cada card (padrão 220 px).
    pub fn card_width(mut self, w: f32) -> Self {
        self.card_width = w;
        self
    }

    /// Fundo suave animado (manchas de `primary` e `accent` por shader). Sem a feature `shaders`
    /// ou com `reduce_motion` cai num `bg_gradient` estático do tema. Padrão: sem fundo.
    pub fn gradient(mut self, on: bool) -> Self {
        self.gradient = on;
        self
    }

    /// Id do card `i` (o mesmo de `cx.is_hovered`).
    pub fn card_id(id: impl Into<ElementId>, i: usize) -> ElementId {
        sub_i(id.into(), "card", i)
    }
}

impl<V: 'static> Component<V> for Welcome<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let mut grid = div().flex_wrap().gap(12.0).justify_center();
        for (i, card) in self.cards.into_iter().enumerate() {
            let cid = Self::card_id(self.id, i);
            let enter = cx.animate_from(sub_i(self.id, "entrada", i), 0.0, 1.0, entry_transition(i));
            let hover = cx.animate(sub_i(self.id, "elevacao", i), if cx.is_hovered(cid) { 1.0 } else { 0.0 }, Transition::ms(150));
            let (lift, blur) = card_lift(hover);
            let desc = card.description.map(|d| text(d).text_size(t.typography.sm).text_color(t.muted_foreground).line_clamp(2));
            let mut e = div()
                .id(cid)
                .flex_col()
                .gap(8.0)
                .p(16.0)
                .w(self.card_width)
                .rounded(t.radius)
                .bg(t.card)
                .border(1.0, t.border)
                .shadow(Color::BLACK.alpha(0.08 + 0.10 * hover), blur)
                .opacity(enter)
                .translate_y((1.0 - enter) * 8.0 + lift)
                .on_hover(|_: &mut V, _, cx| cx.notify())
                .child(div().text_color(t.primary).child(icon(card.icon).size(20.0)))
                .child(text(card.title).text_size(t.typography.sm).font_weight(600).text_color(t.card_foreground))
                .children(desc);
            if let Some(f) = card.on_click {
                e = e.cursor_pointer();
                e.on_click = Some(f);
            }
            grid = grid.child(e);
        }
        let sub = self.subtitle.map(|s| text(s).text_size(t.typography.sm).text_color(t.muted_foreground));
        let shader = if self.gradient { GRADIENT.with(|s| s.clone()) } else { None };
        let root = div().flex_col().items_center().gap(8.0).p(24.0);
        let root = match (backdrop_for(self.gradient, cx.reduce_motion(), shader.is_some()), shader) {
            (WelcomeBackdrop::Shader, Some(sh)) => root.rounded(t.radius).shader(&sh, gradient_params(t)),
            (WelcomeBackdrop::Static, _) => root.rounded(t.radius).bg_gradient(static_gradient(t)),
            _ => root,
        };
        root
            .child(text(self.title).text_size(t.typography.xl).font_weight(600).text_color(t.foreground))
            .children(sub)
            .child(grid.mt(16.0))
    }
}
