//! Peças das telas secundárias (F4): IconButton, EmptyState, Welcome e ShortcutRecorder.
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
    pub rec: ShortcutRecorderState,
    pub rec_note: String,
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

pub fn empty_state(_: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let create = Button::new("es-criar", "Nova conexão").icon(icon("plus")).render(cx);
    let empty = EmptyState::new("Nenhuma conexão").icon("inbox").description("Crie uma conexão para começar a explorar seus dados.").action(create).render(cx);
    let welcome = Welcome::new("es-welcome", "Bem-vindo")
        .subtitle("Comece por uma destas ações.")
        .card(WelcomeCard::new("plus", "Nova conexão").description("Conecte a um banco local ou remoto."))
        .card(WelcomeCard::new("folder-open", "Abrir projeto").description("Retome de onde parou."))
        .card(WelcomeCard::new("book-open", "Documentação").description("Guias e referência."))
        .card(WelcomeCard::new("settings-2", "Preferências").description("Tema, atalhos e editor."))
        .render(cx);
    vec![preview(cx, "EmptyState", empty), preview(cx, "Welcome (cards escalonados, sobem no hover)", welcome)]
}

pub fn shortcut_recorder(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.screens;
    let taken = ["ctrl-s", "ctrl-k"].into_iter().filter_map(|s| higanbana_gpui::Keystroke::parse(s).ok());
    let rec = ShortcutRecorder::new("sr", &d.rec, |v: &mut Gallery| &mut v.screens.rec)
        .taken(taken)
        .on_change(|v: &mut Gallery, ks, cx| {
            v.screens.rec_note = ks.map_or_else(|| "Atalho apagado.".into(), |k| format!("Gravado: {}", k.display()));
            cx.notify();
        })
        .on_conflict(|v: &mut Gallery, ks, _, cx| {
            v.screens.rec_note = format!("{} já está em uso.", ks.display());
            cx.notify();
        })
        .render(cx);
    let note = text(if d.rec_note.is_empty() { "Clique e pressione uma combinação; Ctrl+S e Ctrl+K estão ocupados.".to_owned() } else { d.rec_note.clone() })
        .text_size(cx.theme().typography.sm)
        .text_color(cx.theme().muted_foreground);
    vec![preview(cx, "Gravar atalho (Backspace limpa, Escape cancela)", div().flex_col().gap(12.0).items_center().child(row().child(rec)).child(note))]
}
