//! Peças das telas secundárias (F4): IconButton.
use super::{preview, row};
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

/// Estado das demos desta página.
#[derive(Default)]
pub struct ScreensDemo {
    pub tips: [TooltipState; 4],
    pub bold: bool,
    pub italic: bool,
    pub clicks: u32,
}

fn tip(i: usize) -> impl Fn(&mut Gallery) -> &mut TooltipState {
    move |v: &mut Gallery| &mut v.screens.tips[i]
}

pub fn icon_button(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.screens;
    let refresh = IconButton::new("ib-atualizar", "refresh-cw")
        .tooltip(&d.tips[0], tip(0), "Atualizar")
        .shortcut("f5")
        .on_click(|v: &mut Gallery, _, cx| {
            v.screens.clicks += 1;
            cx.notify();
        })
        .render(cx);
    let save = IconButton::new("ib-salvar", "download").variant(Variant::Outline).tooltip(&d.tips[1], tip(1), "Salvar").shortcut("ctrl-s").render(cx);
    let off = IconButton::new("ib-off", "x").disabled(true).render(cx);
    let ghost = row().child(refresh).child(save).child(off).child(text(format!("Cliques: {}", d.clicks)));
    let bold = IconButton::new("ib-negrito", "bold")
        .toggle(d.bold)
        .on_toggle(|v: &mut Gallery, on, cx| {
            v.screens.bold = on;
            cx.notify();
        })
        .tooltip(&d.tips[2], tip(2), "Negrito")
        .shortcut("ctrl-b")
        .render(cx);
    let italic = IconButton::new("ib-italico", "italic")
        .toggle(d.italic)
        .on_toggle(|v: &mut Gallery, on, cx| {
            v.screens.italic = on;
            cx.notify();
        })
        .tooltip(&d.tips[3], tip(3), "Itálico")
        .shortcut("ctrl-i")
        .render(cx);
    vec![preview(cx, "Ghost, outline e desabilitado", ghost), preview(cx, "Toggle", row().child(bold).child(italic))]
}
