//! Seções da raiz da nuvem em cartões baixos: selo na cor da seção e nome;
//! no hover o cartão sobe 3 px e a borda pega a cor.

use higanbana_gpui::components::{Component, Skeleton};
use higanbana_gpui::prelude::*;
use higanbana_gpui::{Corners, ElementId};

use crate::chrome::nav_entries;
use crate::motion::{rise, transition, QUICK};
use crate::root::Higanbana;
use crate::ui::cover::columns;
use crate::ui::hover;
use crate::ui::SHADOW_MD;

/// Cor de cada seção (tokens do tema): dá identidade aos atalhos.
fn hue(t: &Theme, name: &str) -> Color {
    match name {
        "Animes" => t.primary,
        "Mangás" => t.base.blue,
        "Doramas" => t.base.magenta,
        "Desenhos" => t.base.yellow,
        "OSTs" => t.base.green,
        _ => t.base.cyan,
    }
}

const GAP: f32 = 12.0;

pub fn grid(v: &mut Higanbana, cx: &mut RenderCx<'_, Higanbana>, width: f32) -> Element<Higanbana> {
    let t = cx.theme().clone();
    let list = v.state.sections.clone();
    let count = if list.is_empty() { 6 } else { list.len() };
    let cols = columns(width, 144.0, GAP).min(count).max(1);
    let card_w = (width - GAP * (cols as f32 - 1.0)) / cols as f32;
    let mut grid = div().flex_wrap().gap(GAP);
    if list.is_empty() {
        for i in 0..6 {
            grid = grid.child(Skeleton::new(("secao-esqueleto", i)).w(card_w).h(64.0).render(cx).rounded(t.radius_lg));
        }
        return grid;
    }
    for (i, e) in nav_entries(&list).into_iter().enumerate() {
        let id = ElementId::from(("secao", e.target.as_str()));
        let color = hue(&t, &e.section);
        let badge = div().w(36.0).h(36.0).flex_shrink_0().items_center().justify_center().rounded(t.radius).bg(color.fade(0.14)).child(icon(e.icon).size(14.0).text_color(color));
        let badge = hover::fade(badge, id, 1, move |s| s.bg(color.fade(0.26)));
        let chevron = div().absolute().right(8.0).top(0.0).bottom(0.0).items_center().opacity(0.0).child(icon("chevron-right").size(14.0).text_color(t.muted_foreground));
        let chevron = hover::fade(chevron, id, 2, |s| s.opacity(1.0));
        let ring = hover::layer(id, Corners::all(t.radius_lg), None, Some(color.fade(0.6)));
        let card = div()
            .id(id)
            .relative()
            .w(card_w)
            .h(64.0)
            .px(12.0)
            .gap(12.0)
            .items_center()
            .rounded(t.radius_lg)
            .border(1.0, t.border)
            .bg(t.group_box)
            .cursor_pointer()
            .hover(|s| s.translate_y(-3.0).shadow(Color::BLACK.fade(0.1), SHADOW_MD))
            .hover_transition(transition(QUICK))
            .child(badge)
            .child(div().flex_1().min_w(0.0).line_clamp(1).flex_col().font_weight(500).child(text(e.label.clone())))
            .child(chevron)
            .child(ring);
        let target = e.target.clone();
        let card = card.on_click(move |v: &mut Higanbana, _, cx| {
            v.state.go(target.clone());
            cx.notify();
        });
        grid = grid.child(rise(card, i));
    }
    grid
}
