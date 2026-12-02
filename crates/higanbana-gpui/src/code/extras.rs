//! Comandos extras do editor: ocorrências da palavra sob o cursor, Ctrl+D (próxima
//! ocorrência), ir para linha, formatar o texto todo e zoom da fonte.
use super::find::find_all;
use super::state::CodeEditorState;
use crate::text_input::TextInputState;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// Teto de ocorrências destacadas (texto grande com palavra comum).
pub(crate) const MAX_OCCURRENCES: usize = 500;
/// Limites do zoom da fonte (Ctrl+= / Ctrl+-).
pub(crate) const MIN_FONT: f32 = 8.0;
pub(crate) const MAX_FONT: f32 = 32.0;

/// Versão do texto, palavra e as ocorrências dela.
type OccCache = (u64, String, Rc<[Range<usize>]>);

/// Barra "ir para linha" e caches dos extras.
#[derive(Debug, Clone, Default)]
pub struct ExtrasState {
    pub(crate) goto_open: bool,
    /// Campo da barra "ir para linha" (`linha` ou `linha:coluna`).
    pub goto_query: TextInputState,
    /// Tamanho da fonte escolhido pelo zoom; `None` = o do componente.
    pub(crate) font_size: Option<f32>,
    /// Arraste no gutter: linha onde o arraste começou.
    pub(crate) line_drag: Option<usize>,
    /// (versão, palavra) → ocorrências.
    occ_cache: RefCell<Option<OccCache>>,
}

impl CodeEditorState {
    /// Palavra a destacar: a seleção (se for uma palavra só) ou a palavra que contém o cursor.
    fn occurrence_word(&self) -> Option<Range<usize>> {
        let word = |c: char| self.language.word_char(c);
        if self.has_selection() {
            let r = self.selection();
            let s = &self.text[r.clone()];
            return (s.chars().all(word) && !s.contains('\n')).then_some(r);
        }
        let i = self.caret;
        let left = self.text[..i].char_indices().rev().take_while(|(_, c)| word(*c)).last().map_or(i, |(b, _)| b);
        let right = self.text[i..].char_indices().find(|(_, c)| !word(*c)).map_or(self.text.len(), |(b, _)| i + b);
        (left < right).then_some(left..right)
    }

    /// Outras ocorrências (palavra inteira, com maiúsculas) da palavra sob o cursor ou
    /// da seleção de uma palavra. Vazio quando ela aparece uma vez só.
    pub fn word_occurrences(&self) -> Rc<[Range<usize>]> {
        let Some(r) = self.occurrence_word() else { return Rc::from(Vec::new()) };
        let w = &self.text[r];
        let mut cache = self.extras.occ_cache.borrow_mut();
        if let Some((v, cw, m)) = cache.as_ref()
            && *v == self.version
            && cw == w
        {
            return m.clone();
        }
        let mut all = find_all(&self.text, w, true, true);
        all.truncate(MAX_OCCURRENCES);
        let m: Rc<[Range<usize>]> = if all.len() < 2 { Rc::from(Vec::new()) } else { all.into() };
        *cache = Some((self.version, w.to_owned(), m.clone()));
        m
    }

    /// Ctrl+D: sem seleção seleciona a palavra do cursor; com seleção, pula para a
    /// próxima ocorrência do texto selecionado (dá a volta no fim). `true` se mudou.
    pub fn select_next_occurrence(&mut self) -> bool {
        if !self.has_selection() {
            let before = self.selection();
            self.select_word_at(self.caret);
            return self.selection() != before;
        }
        let sel = self.selection();
        let needle = self.text[sel.clone()].to_owned();
        let found = self.text[sel.end..]
            .find(&needle)
            .map(|k| sel.end + k)
            .or_else(|| self.text[..sel.start].find(&needle));
        match found {
            Some(at) => {
                self.set_selection(at..at + needle.len());
                true
            }
            None => false,
        }
    }

    /// Cursor na linha `line` e coluna `col` (1-based, presas ao texto).
    pub fn go_to(&mut self, line: usize, col: usize) {
        let i = self.offset_of(line.saturating_sub(1), col.saturating_sub(1));
        self.set_caret(i, false);
    }

    /// Lê `linha` ou `linha:coluna` (também `linha,coluna`) e move o cursor. `false` se inválido.
    pub fn go_to_str(&mut self, s: &str) -> bool {
        let s = s.trim();
        let (l, c) = s.split_once([':', ',']).unwrap_or((s, "1"));
        match (l.trim().parse::<usize>(), c.trim().parse::<usize>()) {
            (Ok(l), Ok(c)) if l > 0 => {
                self.go_to(l, c.max(1));
                true
            }
            _ => false,
        }
    }

    /// Campo da barra "ir para linha".
    pub fn goto_query_mut(&mut self) -> &mut TextInputState {
        &mut self.extras.goto_query
    }

    pub fn goto_open(&self) -> bool {
        self.extras.goto_open
    }

    /// Abre a barra "ir para linha" com a linha atual escrita e selecionada.
    pub fn open_goto(&mut self) {
        let (line, _) = self.line_col(self.caret);
        self.extras.goto_open = true;
        self.extras.goto_query.set_text((line + 1).to_string());
        self.extras.goto_query.select_all();
    }

    pub fn close_goto(&mut self) {
        self.extras.goto_open = false;
    }

    /// Enter na barra: pula e fecha. `false` (barra continua aberta) se o texto é inválido.
    pub fn submit_goto(&mut self) -> bool {
        let q = self.extras.goto_query.text().to_owned();
        let ok = self.go_to_str(&q);
        if ok {
            self.close_goto();
        }
        ok
    }

    /// Troca o texto todo pelo resultado de `f` (um passo só de desfazer), mantendo o
    /// cursor na mesma linha/coluna. `false` se `f` não mudou nada.
    pub fn format_with(&mut self, f: impl FnOnce(&str) -> Option<String>) -> bool {
        if self.read_only {
            return false;
        }
        let Some(new) = f(&self.text).filter(|n| *n != self.text) else { return false };
        let (line, col) = self.line_col(self.caret);
        let len = self.text.len();
        self.replace_range(0..len, &new);
        let i = self.offset_of(line, col);
        self.set_caret(i, false);
        true
    }

    /// Tamanho da fonte do zoom (`None` = o padrão do componente).
    pub fn font_size(&self) -> Option<f32> {
        self.extras.font_size
    }

    pub fn set_font_size(&mut self, px: Option<f32>) {
        self.extras.font_size = px.map(|p| p.clamp(MIN_FONT, MAX_FONT));
    }

    /// Soma `delta` ao tamanho atual (`base` quando ainda sem zoom).
    pub fn zoom_by(&mut self, base: f32, delta: f32) {
        let cur = self.extras.font_size.unwrap_or(base);
        self.set_font_size(Some(cur + delta));
    }

    /// Clique no gutter: seleciona a linha `line` inteira (com a quebra); com `extend`,
    /// da linha onde o arraste começou até ela.
    pub fn select_lines_to(&mut self, line: usize, extend: bool) {
        let from = if extend { self.extras.line_drag.unwrap_or(line) } else { line };
        if !extend {
            self.extras.line_drag = Some(line);
        }
        let (a, b) = (from.min(line), from.max(line));
        let start = self.offset_of(a, 0);
        let end_line = self.offset_of(b, 0);
        let end = (self.line_end(end_line) + 1).min(self.text.len());
        // Arrastando para cima o cursor fica no começo (`set_selection` põe o cursor em `range.end`).
        if line < from {
            self.set_selection(end..start);
        } else {
            self.set_selection(start..end);
        }
    }

    /// Clique do mouse no byte `i`: no gutter seleciona a linha (e começa o arraste
    /// por linhas); no texto põe o cursor (`shift` estende).
    pub fn click_at(&mut self, i: usize, in_gutter: bool, shift: bool) {
        if in_gutter {
            let (line, _) = self.line_col(i);
            let extend = shift && self.has_selection();
            self.select_lines_to(line, extend);
        } else {
            self.extras.line_drag = None;
            self.set_caret(i, shift);
        }
    }

    /// Arraste com o botão até o byte `i`: por linhas se começou no gutter, senão
    /// estende a seleção. `true` se mudou.
    pub fn drag_to(&mut self, i: usize) -> bool {
        let before = (self.caret, self.anchor);
        if self.extras.line_drag.is_some() {
            let (line, _) = self.line_col(i);
            self.select_lines_to(line, true);
        } else if self.caret != i {
            self.set_caret(i, true);
        }
        before != (self.caret, self.anchor)
    }
}
