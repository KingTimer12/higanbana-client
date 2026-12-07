//! Conteúdo e visual das células: texto, NULL, booleano, link e elemento livre, mais
//! os tons de linha e de célula do Violet (success 0,15 / destructive 0,18 /
//! warning 0,22).
use super::columns::Align;
use crate::color::Color;
use crate::element::{div, text, Element, ElementId};
use crate::icon::icon;
use crate::style::Styled;
use crate::theme::Theme;
use std::borrow::Cow;

/// O que uma célula mostra.
#[allow(clippy::large_enum_variant)]
pub enum CellContent<V> {
    Text(Cow<'static, str>),
    /// Valor nulo: "NULL" em itálico esmaecido.
    Null,
    /// Caixa de seleção de 14 px (só leitura).
    Bool(bool),
    /// Texto em destaque, sublinhado no hover; `command()`+clique chama `on_follow`.
    Link(Cow<'static, str>),
    Custom(Element<V>),
}

impl<V> CellContent<V> {
    pub fn text(s: impl Into<Cow<'static, str>>) -> Self {
        CellContent::Text(s.into())
    }

    /// Texto que a célula mostra (para o tooltip de texto cortado).
    pub fn as_text(&self) -> Option<&str> {
        match self {
            CellContent::Text(s) | CellContent::Link(s) => Some(s),
            _ => None,
        }
    }

    pub fn is_link(&self) -> bool {
        matches!(self, CellContent::Link(_))
    }
}

/// Tom de uma linha inteira.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RowStyle {
    #[default]
    Normal,
    /// Linha nova, ainda não salva: `success` a 0,15.
    Inserted,
    /// Linha marcada para apagar: `destructive` a 0,18, riscada e esmaecida.
    Deleted,
}

/// Tom de uma célula.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CellStyle {
    #[default]
    Normal,
    /// Valor alterado e não salvo: `warning` a 0,22.
    Edited,
    Success,
    Error,
}

/// Fundo de uma linha (ou `None`).
pub fn row_tint(style: RowStyle, t: &Theme) -> Option<Color> {
    match style {
        RowStyle::Normal => None,
        RowStyle::Inserted => Some(t.success.alpha(0.15)),
        RowStyle::Deleted => Some(t.destructive.alpha(0.18)),
    }
}

/// Fundo de uma célula (ou `None`).
pub fn cell_tint(style: CellStyle, t: &Theme) -> Option<Color> {
    match style {
        CellStyle::Normal => None,
        CellStyle::Edited => Some(t.warning.alpha(0.22)),
        CellStyle::Success => Some(t.success.alpha(0.15)),
        CellStyle::Error => Some(t.destructive.alpha(0.18)),
    }
}

/// Elemento do conteúdo dentro da célula. `link_id`/`hovered` só para links.
pub(crate) fn content<V: 'static>(c: CellContent<V>, align: Align, t: &Theme, link: Option<(ElementId, bool)>) -> Element<V> {
    let right = align == Align::Right;
    let label = |s: Cow<'static, str>| {
        let e = text(s).line_clamp(1).min_w(0.0);
        if right { e } else { e.flex_1() }
    };
    match c {
        CellContent::Text(s) => label(s),
        CellContent::Null => text("NULL").italic().text_color(t.muted_foreground.alpha(0.7)),
        CellContent::Bool(on) => {
            let b = div().w(14.0).h(14.0).flex_shrink_0().rounded(3.0).border(1.0, if on { t.primary } else { t.input }).items_center().justify_center();
            if on { b.bg(t.primary).child(icon("check").size(10.0).text_color(t.primary_foreground)) } else { b }
        }
        CellContent::Link(s) => {
            let (id, hovered) = link.unwrap_or((ElementId::from("link"), false));
            let underline = div().absolute().left(0.0).right(0.0).bottom(0.0).h(1.0).bg(if hovered { t.primary } else { Color::TRANSPARENT });
            div()
                .id(id)
                .relative()
                .min_w(0.0)
                .on_hover(|_, _, cx| cx.notify())
                .text_color(t.primary)
                .child(text(s).line_clamp(1))
                .child(underline)
        }
        CellContent::Custom(e) => e,
    }
}
