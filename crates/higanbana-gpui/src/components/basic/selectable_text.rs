//! SelectableText: texto somente leitura que se seleciona com o mouse e se copia (mensagem de
//! erro, resposta, caminho), sem estado na view.
use super::Component;
use crate::cx::RenderCx;
use crate::element::{selectable_text, Element, ElementId, FlowColors};
use std::borrow::Cow;

/// `SelectableText::new("erro", mensagem).render(cx).text_color(vermelho)`.
///
/// Arrastar seleciona, duplo clique pega a palavra, Shift+clique e Shift+setas estendem,
/// Ctrl/Cmd+A pega tudo e Ctrl/Cmd+C copia. Fonte, tamanho e cor são herdados, como em `text(..)`
/// (sem `line_clamp`). A seleção mora na árvore, pelo `id`: sobrevive às reconstruções enquanto o
/// trecho não muda. O clique fica com o texto: não chega ao `on_click` de um pai.
pub struct SelectableText {
    id: ElementId,
    text: Cow<'static, str>,
}

impl SelectableText {
    pub fn new(id: impl Into<ElementId>, text: impl Into<Cow<'static, str>>) -> Self {
        Self { id: id.into(), text: text.into() }
    }
}

impl<V: 'static> Component<V> for SelectableText {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        selectable_text(self.id, &self.text, FlowColors::from_theme(cx.theme()))
    }
}
