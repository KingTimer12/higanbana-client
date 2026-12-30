//! Seção do polimento (F5, lote C): editor com cursor/rolagem suaves, boas-vindas com gradiente
//! animado, botão com brilho, heatmap do plano e fundo desfocado do Command e dos diálogos.
use super::preview;
use crate::Gallery;
use higanbana_gpui::code::{CodeEditorState, Language};
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

const SQL: &str = "SELECT id, nome, preco\nFROM itens\nWHERE preco > 10\n\tAND estoque > 0\nORDER BY preco DESC\nLIMIT 100; -- uma linha longa o bastante para passar da largura do editor e mostrar a quebra de linha\n";

/// Estado das demos da seção.
pub struct PolishDemo {
    pub code: CodeEditorState,
    pub smooth: bool,
    pub wrap: bool,
    pub cmd: CommandState,
}

impl Default for PolishDemo {
    fn default() -> Self {
        Self { code: CodeEditorState::with_text(SQL.repeat(12)).language(Language::sql()), smooth: true, wrap: true, cmd: CommandState::default() }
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
    let wrap = Switch::new("pol-wrap", d.wrap)
        .on_change(|v: &mut Gallery, on, cx| {
            v.polish.wrap = on;
            cx.notify();
        })
        .render(cx);
    let t = cx.theme();
    let wrap_label = text("Quebra de linha").text_size(t.typography.sm).text_color(t.muted_foreground);
    let label = text("Suave (cursor desliza, rolagem com easing; reduce_motion vai direto)").text_size(t.typography.sm).text_color(t.muted_foreground);
    let editor = CodeEditor::new("pol-code", &d.code, |v: &mut Gallery| &mut v.polish.code).smooth(d.smooth).wrap(d.wrap).render(cx).w(520.0).h(220.0);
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
    let vidro = frost_stage(v, cx);
    vec![
        preview(cx, "CodeEditor .smooth(true) e .wrap(true)", div().flex_col().gap(12.0).child(div().gap(8.0).items_center().child(sw).child(label)).child(div().gap(8.0).items_center().child(wrap).child(wrap_label)).child(editor)),
        preview(cx, "Welcome .gradient(true)", welcome),
        preview(cx, "Command .backdrop_blur(true) sobre um fundo colorido (o Dialog \"Editar perfil\" também desfoca)", vidro),
        preview(cx, "Button e IconButton .glow(true) (o terceiro está desabilitado)", runs),
    ]
}

/// Fundo colorido com listras e uma paleta de comandos fosca por cima: o que passa atrás aparece borrado.
fn frost_stage(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Element<Gallery> {
    let t = cx.theme();
    let stripe = |i: usize| div().flex_1().bg([t.primary, t.destructive, t.warning, t.success, t.info][i % 5].alpha(0.8));
    let bars = div().absolute().inset(0.0).children((0..10).map(stripe));
    let cmd = Command::new("pol-cmd", &v.polish.cmd, |v: &mut Gallery| &mut v.polish.cmd)
        .backdrop_blur(true)
        .placeholder("Buscar…")
        .max_h(160.0)
        .group(CommandGroup::new("Ações").item(CommandItem::new("pol-cmd-a").child(text("Executar consulta"))).item(CommandItem::new("pol-cmd-b").child(text("Abrir plano"))))
        .render(cx);
    let panel = div().w(360.0).border(1.0, t.border).rounded(t.radius_lg).overflow_hidden().child(cmd);
    div().relative().w(520.0).h(240.0).rounded(t.radius).overflow_hidden().child(bars).child(div().absolute().inset(0.0).items_center().justify_center().child(panel))
}
