//! Área de transferência do sistema: texto UTF-8 e formatos ricos (HTML, TSV).
use crate::error::{check, Result};
use higanbana_gpui_sys as sys;

/// Formato lido com [`get`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    /// Só o fragmento (no Windows sem o cabeçalho CF_HTML).
    Html,
    /// Tabela separada por tab (no Windows não há formato padrão: sempre `None`).
    Tsv,
}

impl Format {
    fn raw(self) -> sys::hg_clipboard_format {
        match self {
            Format::Text => sys::hg_clipboard_format_HG_CLIPBOARD_TEXT,
            Format::Html => sys::hg_clipboard_format_HG_CLIPBOARD_HTML,
            Format::Tsv => sys::hg_clipboard_format_HG_CLIPBOARD_TSV,
        }
    }
}

/// Copia `text` para a área de transferência.
pub fn set_text(text: &str) -> Result<()> {
    check(unsafe { sys::hg_clipboard_set_text(text.as_ptr().cast(), text.len()) })
}

/// Troca o conteúdo pelos formatos dados, de uma vez (os `None` ficam de fora).
pub fn set_rich(text: Option<&str>, html: Option<&str>, tsv: Option<&str>) -> Result<()> {
    let item = |format, s: &str| sys::hg_clipboard_item { format, utf8: s.as_ptr().cast(), len: s.len() };
    let items: Vec<sys::hg_clipboard_item> = [(Format::Text, text), (Format::Html, html), (Format::Tsv, tsv)]
        .into_iter()
        .filter_map(|(f, s)| s.map(|s| item(f.raw(), s)))
        .collect();
    check(unsafe { sys::hg_clipboard_set(items.as_ptr(), items.len() as u32) })
}

/// Conteúdo atual no formato pedido (`None` se ausente ou vazio).
pub fn get(format: Format) -> Option<String> {
    read(|out, cap, len| unsafe { sys::hg_clipboard_get(format.raw(), out, cap, len) })
}

/// Texto atual da área de transferência (`None` se vazia ou sem texto).
pub fn get_text() -> Option<String> {
    read(|out, cap, len| unsafe { sys::hg_clipboard_get_text(out, cap, len) })
}

fn read(f: impl Fn(*mut std::os::raw::c_char, usize, &mut usize) -> sys::hg_result) -> Option<String> {
    let mut len = 0usize;
    check(f(std::ptr::null_mut(), 0, &mut len)).ok()?;
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len];
    check(f(buf.as_mut_ptr().cast(), buf.len(), &mut len)).ok()?;
    // Outro processo pode ter trocado o conteúdo entre as duas chamadas.
    buf.truncate(len.min(buf.len()));
    String::from_utf8(buf).ok()
}
