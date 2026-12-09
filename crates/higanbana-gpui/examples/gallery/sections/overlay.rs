//! Seções do grupo sobreposição: Dialog, Tabs, Select, Tooltip e Toast.
use super::{preview, row};
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

const GENRES: [&str; 6] = ["Ação", "Fantasia", "Mistério", "Romance", "Slice of life", "Terror"];

/// O diálogo em si, montado na raiz para cobrir a janela toda.
pub fn dialog(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Element<Gallery> {
    let name = Input::new("dlg-nome", &v.name, |v: &mut Gallery| &mut v.name).render(cx);
    let cancel = Button::new("dlg-cancelar", "Cancelar").variant(Variant::Outline).on_click(close).render(cx);
    let save = Button::new("dlg-salvar", "Salvar alterações")
        .on_click(|v: &mut Gallery, _, cx| {
            v.dialog = false;
            v.toasts.push(Toast::new("Perfil salvo").description(format!("Nome: {}", v.name.text())));
            cx.notify();
        })
        .render(cx);
    Dialog::new("dialogo", v.dialog)
        .backdrop_blur(true)
        .title("Editar perfil")
        .description("Altere seu nome de aventureira. Clique em salvar quando terminar.")
        .width(440.0)
        .child(div().flex_col().gap(6.0).child(text("Nome").text_size(14.0).font_weight(500)).child(name))
        .footer(div().gap(8.0).child(cancel).child(save))
        .on_open_change(|v: &mut Gallery, open, cx| {
            v.dialog = open;
            cx.notify();
        })
        .render(cx)
}

fn close(v: &mut Gallery, _: &MouseEvent, cx: &mut EventCx) {
    v.dialog = false;
    cx.notify();
}

/// Estado dos diálogos de demonstração (tamanhos, ocupado, pilha, confirmação, corpo longo).
#[derive(Default)]
pub struct DialogDemo {
    /// Tamanho aberto (um diálogo por vez).
    pub size: Option<DialogSize>,
    pub busy: bool,
    pub busy_open: bool,
    pub stack_a: bool,
    pub stack_b: bool,
    pub long: bool,
    pub confirm: bool,
    pub dont_ask: Option<bool>,
}

fn opener(id: &'static str, label: &'static str, f: impl Fn(&mut DialogDemo) + 'static) -> Button<Gallery> {
    Button::new(id, label).variant(Variant::Outline).on_click(move |v: &mut Gallery, _, cx| {
        f(&mut v.dlg);
        cx.notify();
    })
}

/// Diálogos das demonstrações, montados na raiz (como `dialog`).
pub fn dialog_demos(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Element<Gallery> {
    let d = &v.dlg;
    let muted = cx.theme().muted_foreground;
    let para = move |s: &'static str| text(s).text_size(14.0).text_color(muted);
    let size = Dialog::new("dlg-tamanho", d.size.is_some())
        .title(format!("Tamanho {:?}", d.size.unwrap_or_default()))
        .description("Largura fixa por tamanho; Full ocupa a janela menos a margem.")
        .size(d.size.unwrap_or_default())
        .child(para("Conteúdo de exemplo."))
        .primary(Button::new("dlg-tamanho-ok", "Fechar").on_click(|v: &mut Gallery, _, cx| {
            v.dlg.size = None;
            cx.notify();
        }))
        .on_open_change(|v: &mut Gallery, _, cx| {
            v.dlg.size = None;
            cx.notify();
        })
        .render(cx);
    let busy_switch = Checkbox::new("dlg-ocupado-sw", d.busy)
        .label("Ocupado (salvando)")
        .on_change(|v: &mut Gallery, b, cx| {
            v.dlg.busy = b;
            cx.notify();
        })
        .render(cx);
    let busy = Dialog::new("dlg-ocupado", d.busy_open)
        .title("Salvar alterações")
        .description("Com busy, os botões ficam desabilitados e o primário mostra um spinner; Escape e clique fora não fecham.")
        .busy(d.busy)
        .child(busy_switch)
        .cancel(Button::new("dlg-ocupado-cancelar", "Cancelar").variant(Variant::Outline).on_click(|v: &mut Gallery, _, cx| {
            v.dlg.busy_open = false;
            cx.notify();
        }))
        .primary(Button::new("dlg-ocupado-salvar", "Salvar").on_click(|v: &mut Gallery, _, cx| {
            v.dlg.busy = true;
            cx.notify();
        }))
        .on_open_change(|v: &mut Gallery, o, cx| {
            v.dlg.busy_open = o;
            cx.notify();
        })
        .render(cx);
    let stack_a = Dialog::new("dlg-pilha-a", d.stack_a)
        .title("Primeiro diálogo")
        .description("Abra o segundo por cima; Escape fecha só o do topo e o foco volta para cá.")
        .size(DialogSize::Lg)
        .primary(opener("dlg-pilha-abrir-b", "Abrir o segundo", |d| d.stack_b = true).variant(Variant::Default))
        .on_open_change(|v: &mut Gallery, o, cx| {
            v.dlg.stack_a = o;
            cx.notify();
        })
        .render(cx);
    let stack_b = Dialog::new("dlg-pilha-b", d.stack_b)
        .title("Segundo diálogo")
        .size(DialogSize::Sm)
        .child(para("Empilhado sobre o primeiro."))
        .on_open_change(|v: &mut Gallery, o, cx| {
            v.dlg.stack_b = o;
            cx.notify();
        })
        .render(cx);
    let mut long = Dialog::new("dlg-longo", d.long)
        .title("Termos de uso")
        .description("Cabeçalho e rodapé fixos; só o corpo rola.")
        .size(DialogSize::Md);
    for i in 1..=40 {
        long = long.child(para(LONG_LINES[i % LONG_LINES.len()]).whitespace_nowrap().when(i == 1, |e| e.font_weight(600)));
    }
    let long = long
        .primary(Button::new("dlg-longo-ok", "Aceitar").on_click(|v: &mut Gallery, _, cx| {
            v.dlg.long = false;
            cx.notify();
        }))
        .on_open_change(|v: &mut Gallery, o, cx| {
            v.dlg.long = o;
            cx.notify();
        })
        .render(cx);
    let confirm = ConfirmDialog::new("dlg-confirmar", d.confirm)
        .title("Apagar a lista?")
        .text("Os 12 títulos salvos serão removidos. Esta ação não pode ser desfeita.")
        .labels("Apagar", "Cancelar")
        .dont_ask_again(d.dont_ask)
        .on_dont_ask_again(|v: &mut Gallery, b, cx| {
            v.dlg.dont_ask = Some(b);
            cx.notify();
        })
        .on_confirm(|v: &mut Gallery, dont, cx| {
            v.dlg.confirm = false;
            let extra = if dont == Some(true) { " (não perguntar de novo)" } else { "" };
            v.toasts.push(Toast::new("Lista apagada").description(format!("Confirmado{extra}")));
            cx.notify();
        })
        .on_cancel(|v: &mut Gallery, _, cx| {
            v.dlg.confirm = false;
            cx.notify();
        })
        .render(cx);
    div().child(size).child(busy).child(stack_a).child(stack_b).child(long).child(confirm)
}

const LONG_LINES: [&str; 4] = [
    "1. O serviço é oferecido como está.",
    "2. Os títulos baixados ficam só neste aparelho.",
    "3. Respeite os direitos de quem publica.",
    "4. Podemos mudar estes termos com aviso prévio.",
];

pub fn dialog_section(_: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let open = Button::new("abrir-dialogo", "Editar perfil")
        .variant(Variant::Outline)
        .on_click(|v: &mut Gallery, _, cx| {
            v.dialog = true;
            Dialog::<Gallery>::open(cx, "dialogo");
        })
        .render(cx);
    let sizes = [("Sm", DialogSize::Sm), ("Md", DialogSize::Md), ("Lg", DialogSize::Lg), ("Xl", DialogSize::Xl), ("Full", DialogSize::Full)]
        .into_iter()
        .enumerate()
        .map(|(i, (label, s))| opener(["dlg-sm", "dlg-md", "dlg-lg", "dlg-xl", "dlg-full"][i], label, move |d| d.size = Some(s)).render(cx));
    let sizes = row().children(sizes);
    let busy = opener("abrir-ocupado", "Salvar (ocupado)", |d| {
        d.busy_open = true;
        d.busy = true;
    })
    .render(cx);
    let stack = opener("abrir-pilha", "Dois empilhados", |d| d.stack_a = true).render(cx);
    let confirm = opener("abrir-confirmar", "Apagar lista", |d| {
        d.confirm = true;
        d.dont_ask.get_or_insert(false);
    })
    .variant(Variant::Destructive)
    .render(cx);
    let long = opener("abrir-longo", "Corpo longo", |d| d.long = true).render(cx);
    vec![
        preview(cx, "Modal", open),
        preview(cx, "Tamanhos", sizes),
        preview(cx, "Ocupado", busy),
        preview(cx, "Pilha", stack),
        preview(cx, "Confirmação", confirm),
        preview(cx, "Corpo longo com rolagem", long),
    ]
}

pub fn tabs(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let muted = cx.theme().muted_foreground;
    let panel = |title: &'static str, body: &'static str| {
        div().flex_col().gap(6.0).pt(12.0).child(text(title).font_weight(600)).child(text(body).text_size(14.0).text_color(muted))
    };
    let tabs = Tabs::new("abas", v.tab, |v: &mut Gallery, i, cx| {
        v.tab = i;
        cx.notify();
    })
    .tab("Sinopse", panel("Frieren", "Depois de derrotar o Rei Demônio, a maga elfa revisita o caminho que trilhou com o grupo do herói."))
    .tab("Episódios", panel("28 episódios", "Temporada 1 completa, com legendas em português."))
    .tab("Elenco", panel("Dublagem", "Atsumi Tanezaki, Kana Ichinose, Chiaki Kobayashi."))
    .render(cx);
    vec![preview(cx, "Abas", div().w(440.0).flex_col().child(tabs))]
}

pub fn select(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let muted = cx.theme().muted_foreground;
    let select = Select::new("genero", &v.genre, |v: &mut Gallery| &mut v.genre)
        .items(GENRES)
        .placeholder("Escolha um gênero")
        .width(220.0)
        .render(cx);
    let chosen = v.genre.selected.map_or("nenhum".to_string(), |i| GENRES[i].to_string());
    let body = div().flex_col().gap(10.0).items_center().child(select).child(text(format!("Escolhido: {chosen}")).text_size(13.0).text_color(muted));
    vec![preview(cx, "Gênero favorito", body)]
}

pub fn tooltip(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let top = Button::new("tip-btn", "Passe o mouse").variant(Variant::Outline).render(cx);
    let top = Tooltip::new("tip", &v.tip, |v: &mut Gallery| &mut v.tip, top, "Adicionar à lista").render(cx);
    let right = Button::new("tip-btn2", "À direita").variant(Variant::Secondary).render(cx);
    let right = Tooltip::new("tip2", &v.tip_side, |v: &mut Gallery| &mut v.tip_side, right, "Dica do lado direito").side(Side::Right).render(cx);
    vec![preview(cx, "Em cima e à direita", row().gap(48.0).child(top).child(right))]
}

pub fn toast(_: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let ok = Button::new("toast-ok", "Mostrar aviso")
        .variant(Variant::Outline)
        .on_click(|v: &mut Gallery, _, cx| {
            v.toasts.push(Toast::new("Episódio adicionado").description("Frieren · Ep. 12 entrou na sua lista."));
            cx.notify();
        })
        .render(cx);
    let err = Button::new("toast-erro", "Mostrar erro")
        .variant(Variant::Destructive)
        .on_click(|v: &mut Gallery, _, cx| {
            v.toasts.push(Toast::new("Falha no download").description("A conexão caiu. Tente de novo.").variant(Variant::Destructive));
            cx.notify();
        })
        .render(cx);
    let kit_ok = Button::new("nota-ok", "Notificar sucesso")
        .variant(Variant::Outline)
        .on_click(|v: &mut Gallery, _, cx| {
            v.notes.push_success("Download concluído");
            cx.notify();
        })
        .render(cx);
    let kit_err = Button::new("nota-erro", "Notificar erro")
        .variant(Variant::Outline)
        .on_click(|v: &mut Gallery, _, cx| {
            v.notes.push_error("Não foi possível baixar o episódio");
            cx.notify();
        })
        .render(cx);
    let pilha = Button::new("toast-pilha", "Empilhar 4 avisos")
        .variant(Variant::Secondary)
        .on_click(|v: &mut Gallery, _, cx| {
            for i in 1..=4 {
                v.toasts.push(Toast::new(format!("Aviso {i}")).description("Passe o mouse para pausar o prazo; arraste para o lado para dispensar.").duration(std::time::Duration::from_secs(8)));
            }
            cx.notify();
        })
        .render(cx);
    let dica = text("Pilha física: os avisos acomodam-se com mola, o prazo congela no hover e no arraste, e arrastar além de ~100 px (ou rápido) dispensa; senão volta elástico.").text_color(cx.theme().muted_foreground);
    vec![
        preview(cx, "Padrão e destrutivo", row().child(ok).child(err)),
        preview(cx, "Pilha física (hover pausa, arrastar dispensa)", row().gap(12.0).child(pilha).child(dica)),
        preview(cx, "Notificação (topo, com ícone)", row().child(kit_ok).child(kit_err)),
    ]
}

/// Dois avisos para a captura `HGUI_GALLERY_STATE=toast`.
pub fn push_demo_toasts(t: &mut Toasts, notes: &mut Toasts) {
    notes.push_success("Download concluído");
    notes.push_error("Não foi possível baixar o episódio");
    t.push(Toast::new("Episódio adicionado").description("Frieren · Ep. 12 entrou na sua lista."));
    t.push(Toast::new("Falha no download").description("A conexão caiu. Tente de novo.").variant(Variant::Destructive));
}
