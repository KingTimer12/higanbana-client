//! Seção do ContextMenu: menu no botão direito (submenu, atalhos, ✓, ●, desabilitado,
//! destrutivo) e o DropdownMenu, que é o mesmo menu preso a um botão.
use super::preview;
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

const ZOOM: [&str; 3] = ["75%", "100%", "150%"];

fn itens(v: &Gallery) -> Vec<MenuItem<Gallery>> {
    let zoom = (0..ZOOM.len()).map(|i| MenuItem::radio(ZOOM[i], v.ctx_zoom == i, move |g: &mut Gallery, _| g.ctx_zoom = i)).collect();
    vec![
        MenuItem::action("Voltar", |g: &mut Gallery, _| g.ctx_last = "Voltar").icon("arrow-left").shortcut("alt-left"),
        MenuItem::action("Avançar", |g: &mut Gallery, _| g.ctx_last = "Avançar").icon("arrow-right").disabled(true),
        MenuItem::action("Recarregar", |g: &mut Gallery, _| g.ctx_last = "Recarregar").icon("refresh-cw").shortcut("ctrl-r"),
        MenuItem::separator(),
        MenuItem::check("Mostrar grade", v.ctx_grid, |g: &mut Gallery, _| g.ctx_grid = !g.ctx_grid),
        MenuItem::submenu("Zoom", zoom),
        MenuItem::submenu(
            "Compartilhar",
            vec![
                MenuItem::action("Copiar link", |g: &mut Gallery, _| g.ctx_last = "Copiar link").shortcut("ctrl-shift-c"),
                MenuItem::action("E-mail", |g: &mut Gallery, _| g.ctx_last = "E-mail"),
            ],
        ),
        MenuItem::separator(),
        MenuItem::action("Excluir", |g: &mut Gallery, _| g.ctx_last = "Excluir").icon("circle-x").shortcut("delete").destructive(),
    ]
}

pub fn menu(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let t = cx.theme();
    let (border, muted) = (t.border, t.muted_foreground);
    let area = div()
        .w(420.0)
        .h(180.0)
        .rounded(t.radius)
        .border(1.0, border)
        .items_center()
        .justify_center()
        .child(text("Clique com o botão direito aqui").text_size(14.0).text_color(muted));
    let ctx = ContextMenu::new("galeria-ctx", &v.ctx_menu, |g: &mut Gallery| &mut g.ctx_menu).target(area).items(itens(v)).render(cx);
    let status = text(format!("Última ação: {} · grade {} · zoom {}", v.ctx_last, if v.ctx_grid { "ligada" } else { "desligada" }, ZOOM[v.ctx_zoom]))
        .text_size(12.0)
        .text_color(muted);
    let gatilho = Button::new("galeria-dd", "Opções").variant(Variant::Outline).trailing_icon(icon("chevron-down").size(14.0)).render(cx);
    let dd = DropdownMenu::new("galeria-dd-menu", &v.menu, |g: &mut Gallery| &mut g.menu, gatilho).items(itens(v)).render(cx);
    let vazio = DropdownMenu::new("galeria-dd-vazio", &MenuState::default(), |g: &mut Gallery| &mut g.menu, Button::new("galeria-dd-off", "Sem itens").variant(Variant::Outline).disabled(true).render(cx)).render(cx);
    vec![
        preview(cx, "Menu de contexto", div().flex_col().gap(8.0).child(ctx).child(status)),
        preview(cx, "DropdownMenu (mesmo menu, ancorado abaixo)", div().gap(12.0).child(dd).child(vazio)),
    ]
}
