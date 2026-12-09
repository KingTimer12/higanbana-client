//! Peças das telas secundárias (F4): IconButton, EmptyState, Welcome, ShortcutRecorder e LogView.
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
    pub log: LogState,
    pub log_empty: LogState,
    pub log_live: bool,
    pub log_seq: u64,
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

/// Linha falsa de log, variando o nível pelo número.
fn fake_line(v: &mut Gallery) {
    let n = v.screens.log_seq;
    v.screens.log_seq += 1;
    let (level, msg) = match n % 11 {
        3 => (LogLevel::Warn, format!("[{n:05}] requisição lenta: 812 ms em /api/itens")),
        7 => (LogLevel::Error, format!("[{n:05}] falha ao conectar em 10.0.0.4:5432 (tentativa {})", n % 5 + 1)),
        5 | 9 => (LogLevel::Debug, format!("[{n:05}] cache: {} entradas, {} expiradas", 100 + n % 37, n % 7)),
        1 => (LogLevel::Trace, format!("[{n:05}] poll → nada novo")),
        _ => (LogLevel::Info, format!("[{n:05}] GET /api/itens 200 ({} ms)", 3 + n % 40)),
    };
    v.screens.log.push(level, &msg);
}

fn tick(v: &mut Gallery, cx: &mut EventCx) {
    if !v.screens.log_live {
        return;
    }
    fake_line(v);
    cx.spawn_timer(std::time::Duration::from_millis(250), tick);
    cx.notify();
}

pub fn log_view(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.screens;
    let btn = |id: &'static str, label: &'static str| Button::new(id, label).size(ComponentSize::Compact).variant(Variant::Outline);
    let live = Button::new("log-live", if d.log_live { "Pausar" } else { "Ao vivo" })
        .size(ComponentSize::Compact)
        .variant(if d.log_live { Variant::Secondary } else { Variant::Outline })
        .on_click(|v: &mut Gallery, _, cx| {
            v.screens.log_live ^= true;
            tick(v, cx);
            cx.notify();
        })
        .render(cx);
    let one = btn("log-one", "+1 linha")
        .on_click(|v: &mut Gallery, _, cx| {
            fake_line(v);
            cx.notify();
        })
        .render(cx);
    let many = btn("log-many", "+10 000 linhas")
        .on_click(|v: &mut Gallery, _, cx| {
            for _ in 0..10_000 {
                fake_line(v);
            }
            cx.notify();
        })
        .render(cx);
    let multi = btn("log-multi", "Pilha (várias linhas)")
        .on_click(|v: &mut Gallery, _, cx| {
            v.screens.log.push(LogLevel::Error, "panic: índice fora do limite\n  em itens::buscar (src/itens.rs:42)\n  em api::get (src/api.rs:17)\n");
            cx.notify();
        })
        .render(cx);
    let clear = btn("log-clear", "Limpar")
        .on_click(|v: &mut Gallery, _, cx| {
            v.screens.log.clear();
            cx.notify();
        })
        .render(cx);
    let t = cx.theme();
    let frame = |body: Element<Gallery>| div().w(680.0).h(320.0).flex_col().rounded(t.radius).border(1.0, t.border).overflow_hidden().child(body);
    let log = LogView::new("log-demo", &d.log, |v: &mut Gallery| &mut v.screens.log).empty("Sem registros. Use os botões acima.").render(cx);
    let hint = text(format!("{} linhas. Clique seleciona (Shift estende); Cmd/Ctrl+C copia, Cmd/Ctrl+A tudo, Cmd/Ctrl+F busca.", d.log.len()))
        .text_size(t.typography.sm)
        .text_color(t.muted_foreground);
    let empty = LogView::new("log-vazio", &d.log_empty, |v: &mut Gallery| &mut v.screens.log_empty).render(cx);
    vec![
        preview(
            cx,
            "Log que cresce (segue o fim; role para cima e aparece \"↓ ir ao fim\")",
            div().flex_col().gap(12.0).items_center().child(row().child(live).child(one).child(many).child(multi).child(clear)).child(frame(log)).child(hint),
        ),
        preview(cx, "Vazio", frame(empty)),
    ]
}
