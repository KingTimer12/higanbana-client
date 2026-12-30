//! Seção do DocumentTabs: muitas abas (transbordo), não salvas, carregando, fixadas e vazio.
use super::preview;
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

/// Dados de exemplo da aba `id` (título renomeado pelo app, se houver).
fn doc(v: &Gallery, id: u64) -> DocTab {
    let names = ["main.rs", "lib.rs", "Cargo.toml", "README.md", "app.tsx", "style.css", "query.sql", "notes.txt"];
    let icons = ["code", "code", "settings-2", "book-open", "square-code", "palette", "layout-list", "scroll-text"];
    let k = (id as usize) % names.len();
    let title = v.doc_titles.get(&id).cloned().unwrap_or_else(|| format!("{}{}", id, names[k]));
    // Uma cor por conexão: produção em vermelho, homologação em amarelo.
    let color = [None, Some(rgb(0xef4444)), Some(rgb(0xeab308))][(id as usize) % 3];
    DocTab::new(id, title).icon(icons[k]).unsaved(id % 4 == 2).loading(id % 7 == 3).color(color)
}

fn frame(cx: &RenderCx<'_, Gallery>, body: Element<Gallery>) -> Element<Gallery> {
    let t = cx.theme();
    div().w(640.0).rounded(t.radius).border(1.0, t.border).overflow_hidden().flex_col().child(body)
}

pub fn doc_tabs(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let many = DocumentTabs::new("doc-tabs", &v.doc_tabs, |v: &mut Gallery| &mut v.doc_tabs)
        .tabs(v.doc_tabs.order.iter().map(|&id| doc(v, id)))
        // Não salvas pedem confirmação no app real; aqui o veto é só não fechar.
        .on_close(|_: &mut Gallery, id, _| id % 4 != 2)
        .on_rename(|v: &mut Gallery, id, name, _| {
            v.doc_titles.insert(id, name);
        })
        .render(cx);
    let add = Button::new("doc-tabs-add", "Nova aba")
        .variant(Variant::Outline)
        .size(ComponentSize::Sm)
        .on_click(|v: &mut Gallery, _, cx| {
            v.doc_next += 1;
            let id = v.doc_next;
            v.doc_tabs.open(id);
            cx.notify();
        })
        .render(cx);
    let few = DocumentTabs::new("doc-tabs-few", &v.doc_few, |v: &mut Gallery| &mut v.doc_few).tabs(v.doc_few.order.iter().map(|&id| doc(v, id))).render(cx);
    let empty = DocumentTabs::new("doc-tabs-empty", &v.doc_empty, |v: &mut Gallery| &mut v.doc_empty).empty("Nenhum documento aberto").render(cx);
    let t = cx.theme();
    let hint = text("Duplo clique renomeia; botão do meio fecha; botão direito abre o menu; arraste para reordenar. Abas com ponto (não salvas) vetam o fechar.")
        .text_size(12.0)
        .text_color(t.muted_foreground);
    vec![
        preview(cx, "Muitas abas: transbordo, fixada, não salvas e carregando", div().flex_col().gap(8.0).child(frame(cx, many)).child(div().gap(8.0).items_center().child(add).child(hint))),
        preview(cx, "Poucas abas", frame(cx, few)),
        preview(cx, "Vazio", frame(cx, empty)),
    ]
}
