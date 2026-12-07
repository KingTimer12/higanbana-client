//! Callout: aviso em bloco (info, aviso, erro, sucesso) com ícone, título, texto e ação opcional.
use super::Component;
use crate::color::Color;
use crate::cx::RenderCx;
use crate::element::{div, text, Element};
use crate::style::Styled;
use crate::theme::Theme;
use std::borrow::Cow;

/// Tipo do aviso: define cor e ícone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CalloutKind {
    #[default]
    Info,
    Warning,
    Error,
    Success,
}

/// Cores de um callout: destaque (ícone e título), fundo e borda.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalloutColors {
    pub accent: Color,
    pub bg: Color,
    pub border: Color,
}

impl CalloutKind {
    /// Ícone Lucide do tipo.
    pub fn icon(self) -> &'static str {
        match self {
            CalloutKind::Info => "info",
            CalloutKind::Warning => "triangle-alert",
            CalloutKind::Error => "circle-x",
            CalloutKind::Success => "circle-check",
        }
    }

    /// Cores do tema para o tipo: fundo e borda são o destaque translúcido.
    pub fn colors(self, t: &Theme) -> CalloutColors {
        let accent = match self {
            CalloutKind::Info => t.info,
            CalloutKind::Warning => t.warning,
            CalloutKind::Error => t.destructive,
            CalloutKind::Success => t.success,
        };
        CalloutColors { accent, bg: accent.alpha(if t.dark { 0.12 } else { 0.08 }), border: accent.alpha(0.4) }
    }
}

/// `Callout::new(CalloutKind::Warning, "Sem conexão").description("..").action(botao)`.
pub struct Callout<V> {
    kind: CalloutKind,
    title: Cow<'static, str>,
    description: Option<Cow<'static, str>>,
    action: Option<Element<V>>,
    icon: Option<&'static str>,
}

impl<V> Callout<V> {
    pub fn new(kind: CalloutKind, title: impl Into<Cow<'static, str>>) -> Self {
        Self { kind, title: title.into(), description: None, action: None, icon: None }
    }

    /// Texto abaixo do título (muted).
    pub fn description(mut self, d: impl Into<Cow<'static, str>>) -> Self {
        self.description = Some(d.into());
        self
    }

    /// Elemento à direita (ex.: um `Button` pequeno "Tentar de novo").
    pub fn action(mut self, e: impl Into<Element<V>>) -> Self {
        self.action = Some(e.into());
        self
    }

    /// Troca o ícone padrão do tipo.
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }
}

impl<V: 'static> Component<V> for Callout<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let c = self.kind.colors(t);
        let ic = crate::icon::icon(self.icon.unwrap_or(self.kind.icon())).size(16.0).text_color(c.accent);
        let body = div()
            .flex_col()
            .flex_1()
            .min_w(0.0)
            .gap(2.0)
            .child(text(self.title).text_size(t.typography.sm).font_weight(500).text_color(t.foreground))
            .children(self.description.map(|d| text(d).text_size(t.typography.sm).text_color(t.muted_foreground)));
        div()
            .w_full()
            .gap(12.0)
            .px(16.0)
            .py(12.0)
            .rounded(t.radius)
            .bg(c.bg)
            .border(1.0, c.border)
            .child(div().pt(2.0).flex_shrink_0().child(ic))
            .child(body)
            .children(self.action.map(|a| div().flex_shrink_0().items_center().child(a)))
    }
}
