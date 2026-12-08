//! Edição: inserir, apagar e área de transferência.
use super::nav::{next_grapheme, next_word, prev_word};
use super::state::TextInputState;

/// Destino de copiar/colar. O app usa a área de transferência do sistema;
/// testes usam uma em memória.
pub trait Clipboard {
    fn set_text(&mut self, text: &str);
    fn get_text(&mut self) -> Option<String>;

    /// Grava um item. Esta implementação padrão só guarda o texto (ou o TSV, sem texto);
    /// a do sistema grava todos os formatos de uma vez.
    fn write(&mut self, item: &ClipboardItem) {
        if let Some(t) = item.as_text().or(item.as_tsv()) {
            self.set_text(t);
        }
    }

    /// Lê o conteúdo atual como item (`None` se vazio ou sem formato conhecido).
    fn read(&mut self) -> Option<ClipboardItem> {
        self.get_text().map(ClipboardItem::text)
    }
}

/// Conteúdo da área de transferência: texto puro e, opcionalmente, HTML e tabela (TSV),
/// gravados juntos (quem cola escolhe o formato: o Excel pega a tabela, o editor o texto).
/// `ClipboardItem::text(t).html(h).tsv(tabela)`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClipboardItem {
    text: Option<String>,
    html: Option<String>,
    tsv: Option<String>,
}

impl ClipboardItem {
    /// Item com texto.
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: Some(text.into()), ..Self::default() }
    }

    /// Acrescenta um fragmento HTML (ex.: `grid_html`). No Windows vai como "HTML Format"
    /// com o cabeçalho CF_HTML; no macOS como `public.html`.
    pub fn html(mut self, html: impl Into<String>) -> Self {
        self.html = Some(html.into());
        self
    }

    /// Acrescenta uma tabela separada por tab. No macOS vai como
    /// `public.utf8-tab-separated-values-text`; o Windows não tem formato padrão e usa o
    /// texto (sem texto no item, a tabela vira o texto).
    pub fn tsv(mut self, tsv: impl Into<String>) -> Self {
        self.tsv = Some(tsv.into());
        self
    }

    /// O texto do item, se houver.
    pub fn as_text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// O HTML do item, se houver.
    pub fn as_html(&self) -> Option<&str> {
        self.html.as_deref()
    }

    /// A tabela (TSV) do item, se houver.
    pub fn as_tsv(&self) -> Option<&str> {
        self.tsv.as_deref()
    }

    /// Sem nenhum formato.
    pub fn is_empty(&self) -> bool {
        self.text.is_none() && self.html.is_none() && self.tsv.is_none()
    }
}

/// Área de transferência do sistema (Windows e macOS).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClipboard;

impl Clipboard for SystemClipboard {
    fn set_text(&mut self, text: &str) {
        if let Err(e) = crate::gfx::clipboard::set_text(text) {
            eprintln!("higanbana-gpui: copiar falhou: {e}");
        }
    }

    fn get_text(&mut self) -> Option<String> {
        crate::gfx::clipboard::get_text()
    }

    fn write(&mut self, item: &ClipboardItem) {
        if let Err(e) = crate::gfx::clipboard::set_rich(item.as_text(), item.as_html(), item.as_tsv()) {
            eprintln!("higanbana-gpui: copiar falhou: {e}");
        }
    }

    fn read(&mut self) -> Option<ClipboardItem> {
        use crate::gfx::clipboard::{get, Format};
        let item = ClipboardItem { text: get(Format::Text), html: get(Format::Html), tsv: get(Format::Tsv) };
        (!item.is_empty()).then_some(item)
    }
}

impl TextInputState {
    /// Substitui a seleção (ou insere no cursor) por `s`. Quebras de linha viram espaço.
    pub fn insert(&mut self, s: &str) {
        let r = self.selection();
        self.reserve_secret(s.len());
        if s.contains(['\n', '\r']) {
            let clean = zeroize::Zeroizing::new(s.replace("\r\n", " ").replace(['\n', '\r'], " "));
            self.text.replace_range(r.clone(), &clean);
            self.caret = r.start + clean.len();
        } else {
            self.text.replace_range(r.clone(), s);
            self.caret = r.start + s.len();
        }
        self.anchor = self.caret;
        self.touch();
    }

    /// Apaga a seleção; devolve `false` se não havia.
    fn delete_selection(&mut self) -> bool {
        if !self.has_selection() {
            return false;
        }
        self.insert("");
        true
    }

    /// Backspace (Ctrl = palavra). Apaga por codepoint para trás — como os editores
    /// do sistema, desfaz acentos combinantes um a um; nunca parte UTF-8.
    pub fn backspace(&mut self, word: bool) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.caret == 0 {
            return false;
        }
        let from = if word {
            prev_word(&self.text, self.caret)
        } else {
            self.text[..self.caret].char_indices().next_back().map_or(0, |(b, _)| b)
        };
        self.text.replace_range(from..self.caret, "");
        self.caret = from;
        self.anchor = from;
        self.touch();
        true
    }

    /// Delete (Ctrl = palavra), por grafema para frente.
    pub fn delete(&mut self, word: bool) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.caret >= self.text.len() {
            return false;
        }
        let to = if word { next_word(&self.text, self.caret) } else { next_grapheme(&self.text, self.caret) };
        self.text.replace_range(self.caret..to, "");
        self.anchor = self.caret;
        self.touch();
        true
    }

    /// Ctrl+C: copia a seleção. `false` se não havia seleção.
    pub fn copy(&self, clip: &mut dyn Clipboard) -> bool {
        if !self.has_selection() {
            return false;
        }
        clip.set_text(self.selected_text());
        true
    }

    /// Ctrl+X.
    pub fn cut(&mut self, clip: &mut dyn Clipboard) -> bool {
        self.copy(clip) && self.delete_selection()
    }

    /// Ctrl+V.
    pub fn paste(&mut self, clip: &mut dyn Clipboard) -> bool {
        match clip.get_text() {
            Some(t) if !t.is_empty() => {
                let t = zeroize::Zeroizing::new(t);
                self.insert(&t);
                true
            }
            _ => false,
        }
    }
}
