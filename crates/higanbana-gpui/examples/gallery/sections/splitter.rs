//! Seção do Splitter: painéis redimensionáveis na horizontal e na vertical.
use super::preview;
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

/// Conteúdo de exemplo de um painel: título e uma linha de apoio.
fn pane(cx: &RenderCx<'_, Gallery>, title: &'static str, hint: &'static str, bg: Color) -> Element<Gallery> {
    let t = cx.theme();
    div()
        .size_full()
        .flex_col()
        .gap(4.0)
        .p(12.0)
        .bg(bg)
        .child(text(title).text_size(14.0).font_weight(600))
        .child(text(hint).text_size(12.0).text_color(t.muted_foreground))
}

/// Moldura com altura fixa para o splitter ter onde se esticar.
fn frame(cx: &RenderCx<'_, Gallery>, body: Element<Gallery>) -> Element<Gallery> {
    let t = cx.theme();
    div().w(640.0).h(260.0).rounded(t.radius).border(1.0, t.border).overflow_hidden().child(body)
}

pub fn splitter(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let t = cx.theme();
    let (side, main, insp) = (
        pane(cx, "Biblioteca", "Duplo clique na alça recolhe", t.muted),
        pane(cx, "Episódios", "Flex: absorve a sobra", t.background),
        pane(cx, "Detalhes", "Mín. 120 px, máx. 280 px", t.muted),
    );
    let h = Splitter::horizontal("split-h", &v.split, |v: &mut Gallery| &mut v.split)
        .panel(Panel::new(side).size(PanelSize::Px(180.0)).min(120.0).collapsible())
        .panel(Panel::new(main).flex().min(160.0))
        .panel(Panel::new(insp).size(PanelSize::Px(180.0)).min(120.0).max(280.0))
        .on_resize(|v: &mut Gallery, s, _| v.split_sizes = s.iter().map(|x| x.round()).collect())
        .render(cx);
    let sizes = format!("Tamanhos: {:?}", v.split_sizes);
    let (top, bottom) = (pane(cx, "Editor", "Fração 60%", t.background), pane(cx, "Terminal", "Recolhível", t.muted));
    let vsplit = Splitter::vertical("split-v", &v.split_v, |v: &mut Gallery| &mut v.split_v)
        .panel(Panel::new(top).size(PanelSize::Fraction(0.6)).min(60.0))
        .panel(Panel::new(bottom).size(PanelSize::Fraction(0.4)).min(48.0).collapsible())
        .render(cx);
    let muted = t.muted_foreground;
    vec![
        preview(cx, "Horizontal, três painéis", div().flex_col().gap(8.0).child(frame(cx, h)).child(text(sizes).text_size(12.0).text_color(muted))),
        preview(cx, "Vertical", frame(cx, vsplit)),
    ]
}
