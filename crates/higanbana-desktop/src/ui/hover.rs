//! Hover com fade (como o `HoverFade` da master): uma camada por cima/baixo do card acende em
//! QUICK. O fade acontece na pintura; a tela não é reconstruída.

use higanbana_gpui::prelude::*;
use higanbana_gpui::{Corners, ElementId, Style};

use crate::motion::{transition, QUICK};
use crate::root::Higanbana;

/// Reconstrói a tela quando o mouse entra ou sai de `e`: só para quem muda de forma no hover
/// (`cx.is_hovered`). Para cor, opacidade e deslocamento use `fade`/`layer`.
pub fn watch(e: Element<Higanbana>, id: impl Into<ElementId>) -> Element<Higanbana> {
    e.id(id).on_hover(|_: &mut Higanbana, _, cx| cx.notify())
}

/// `e` vai ao estilo `on` enquanto o mouse está sobre o elemento `id` (ele ou um ancestral).
/// `part` distingue as partes do mesmo card.
pub fn fade(e: Element<Higanbana>, id: ElementId, part: usize, on: impl Fn(Style) -> Style + 'static) -> Element<Higanbana> {
    e.id(ElementId(id.0.rotate_left(13) ^ (0x686f_7665_7200 + part as u64))).hover(on).hover_group(id).hover_transition(transition(QUICK))
}

/// Camada que cobre o pai (`relative`), com fundo `fill` e/ou borda de 1 px `border`, acesa
/// enquanto o mouse está sobre o elemento `id`.
pub fn layer(id: ElementId, radius: Corners<f32>, fill: Option<Color>, border: Option<Color>) -> Element<Higanbana> {
    let d = div().absolute().top(0.0).left(0.0).size_full().rounded_corners(radius).opacity(0.0);
    let mut d = fade(d, id, 0, |s| s.opacity(1.0));
    if let Some(c) = fill {
        d = d.bg(c);
    }
    if let Some(c) = border {
        d = d.border(1.0, c);
    }
    d
}
