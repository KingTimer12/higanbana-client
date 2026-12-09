//! Seção do polimento (F5, lote C): editor com cursor/rolagem suaves, boas-vindas com gradiente
//! animado, botão com brilho, heatmap do plano e fundo desfocado do Command e dos diálogos.
use super::preview;
use crate::Gallery;
use higanbana_gpui::code::{CodeEditorState, Language};
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

const SQL: &str = "SELECT id, nome, preco\nFROM itens\nWHERE preco > 10\n\tAND estoque > 0\nORDER BY preco DESC\nLIMIT 100;\n";

/// Estado das demos da seção.
pub struct PolishDemo {
    pub code: CodeEditorState,
    pub smooth: bool,
}

impl Default for PolishDemo {
    fn default() -> Self {
        Self { code: CodeEditorState::with_text(SQL.repeat(12)).language(Language::sql()), smooth: true }
    }
}

pub fn polimento(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.polish;
    let sw = Switch::new("pol-smooth", d.smooth)
        .on_change(|v: &mut Gallery, on, cx| {
            v.polish.smooth = on;
            cx.notify();
        })
        .render(cx);
    let t = cx.theme();
    let label = text("Suave (cursor desliza, rolagem com easing; reduce_motion vai direto)").text_size(t.typography.sm).text_color(t.muted_foreground);
    let editor = CodeEditor::new("pol-code", &d.code, |v: &mut Gallery| &mut v.polish.code).smooth(d.smooth).render(cx).w(520.0).h(220.0);
    let welcome = Welcome::new("pol-welcome", "Bem-vindo")
        .subtitle("Fundo com manchas que vagueiam (parado com reduce_motion).")
        .gradient(true)
        .card(WelcomeCard::new("plus", "Nova conexão").description("Conecte a um banco."))
        .card(WelcomeCard::new("folder-open", "Abrir projeto").description("Retome de onde parou."))
        .render(cx);
    let run = Button::new("pol-run", "Run").icon(icon("play")).glow(true).render(cx);
    let run_icon = IconButton::new("pol-run-i", "play").variant(Variant::Default).glow(true).render(cx);
    let run_off = Button::new("pol-run-off", "Run").icon(icon("play")).glow(true).disabled(true).render(cx);
    let runs = div().gap(16.0).items_center().child(run).child(run_icon).child(run_off);
    vec![
        preview(cx, "CodeEditor .smooth(true)", div().flex_col().gap(12.0).child(div().gap(8.0).items_center().child(sw).child(label)).child(editor)),
        preview(cx, "Welcome .gradient(true)", welcome),
        preview(cx, "Button e IconButton .glow(true) (o terceiro está desabilitado)", runs),
    ]
}
