//! Movimento do cursor no editor: grafema, palavra, linha (com coluna lembrada),
//! início inteligente da linha, página e documento.
use super::highlight::TokenKind;
use super::lines::byte_at_col;
use super::state::CodeEditorState;
use super::wrap::WrapMap;
use crate::text_input::nav::{next_grapheme, next_word, prev_grapheme, prev_word};

impl CodeEditorState {
    /// Esquerda (`word` = palavra; `extend` = Shift). Sem Shift recolhe a seleção ao início.
    pub fn move_left(&mut self, word: bool, extend: bool) {
        let to = if !extend && self.has_selection() {
            self.selection().start
        } else if word {
            prev_word(&self.text, self.caret)
        } else {
            prev_grapheme(&self.text, self.caret)
        };
        self.set_caret(to, extend);
    }

    pub fn move_right(&mut self, word: bool, extend: bool) {
        let to = if !extend && self.has_selection() {
            self.selection().end
        } else if word {
            next_word(&self.text, self.caret)
        } else {
            next_grapheme(&self.text, self.caret)
        };
        self.set_caret(to, extend);
    }

    /// Sobe (`lines` < 0) ou desce `|lines|` linhas mantendo a coluna visual lembrada.
    /// Passar da primeira/última linha vai para o começo/fim do texto.
    pub fn move_lines(&mut self, lines: isize, extend: bool) {
        if !extend && self.has_selection() && lines.unsigned_abs() == 1 {
            let edge = if lines < 0 { self.selection().start } else { self.selection().end };
            self.set_caret(edge, false);
        }
        if let Some(map) = self.wrap_map() {
            return self.move_rows(&map, lines, extend);
        }
        let goal = self.goal_col.unwrap_or_else(|| self.visual_col(self.caret));
        let mut start = self.line_start(self.caret);
        let mut to = None;
        for _ in 0..lines.unsigned_abs() {
            if lines < 0 {
                if start == 0 {
                    to = Some(0);
                    break;
                }
                start = self.line_start(start - 1);
            } else {
                let end = self.line_end(start);
                if end == self.text.len() {
                    to = Some(end);
                    break;
                }
                start = end + 1;
            }
        }
        let to = to.unwrap_or_else(|| {
            let end = self.line_end(start);
            start + byte_at_col(&self.text[start..end], goal as f32, self.config.tab_size)
        });
        self.set_caret_keeping(goal, to, extend);
    }

    /// `move_lines` por linhas de tela (com quebra).
    fn move_rows(&mut self, map: &WrapMap, by: isize, extend: bool) {
        let snap = self.snapshot();
        let rows = snap.rows(Some(map));
        let (row, col) = rows.cell_of(self.caret);
        let goal = self.goal_col.unwrap_or(col);
        let to = match row.checked_add_signed(by) {
            None => 0,
            Some(r) if r >= rows.len() => self.text.len(),
            Some(r) => rows.index_at(r, goal as f32),
        };
        self.set_caret_keeping(goal, to, extend);
    }

    fn set_caret_keeping(&mut self, goal: usize, to: usize, extend: bool) {
        self.caret = to;
        if !extend {
            self.anchor = to;
        }
        self.goal_col = Some(goal);
        self.touch();
    }

    /// Começo e fim da linha de tela do cursor, se ela é só um pedaço da linha do texto.
    fn wrapped_row(&self) -> Option<(usize, usize, bool)> {
        let map = self.wrap_map()?;
        let snap = self.snapshot();
        let rows = snap.rows(Some(&map));
        let row = rows.row_of(self.caret);
        Some((rows.range(row).start, rows.end(row), rows.is_first(row)))
    }

    /// Home: primeiro caractere não branco; de novo, coluna 0. Num pedaço de linha quebrada, o
    /// começo dele; de novo, o da linha.
    pub fn move_home(&mut self, extend: bool) {
        if let Some((start, _, false)) = self.wrapped_row()
            && start != self.caret
        {
            return self.set_caret(start, extend);
        }
        let start = self.line_start(self.caret);
        let end = self.line_end(start);
        let indent = start + self.text[start..end].len() - self.text[start..end].trim_start().len();
        let to = if self.caret == indent { start } else { indent };
        self.set_caret(to, extend);
    }

    /// End: fim da linha. Numa linha quebrada, o fim do pedaço; de novo, o da linha.
    pub fn move_end(&mut self, extend: bool) {
        let end = match self.wrapped_row() {
            Some((_, end, _)) if end != self.caret => end,
            _ => self.line_end(self.caret),
        };
        self.set_caret(end, extend);
    }

    pub fn move_doc_start(&mut self, extend: bool) {
        self.set_caret(0, extend);
    }

    pub fn move_doc_end(&mut self, extend: bool) {
        self.set_caret(self.text.len(), extend);
    }

    /// Seleciona a palavra (segundo a linguagem) sob `index`; fora de palavra, só o caractere.
    pub fn select_word_at(&mut self, index: usize) {
        let i = index.min(self.text.len());
        let lang = self.language.clone();
        let word = |c: char| lang.word_char(c);
        let left = self.text[..i].char_indices().rev().take_while(|(_, c)| word(*c)).last().map_or(i, |(b, _)| b);
        let right = self.text[i..].char_indices().find(|(_, c)| !word(*c)).map_or(self.text.len(), |(b, _)| i + b);
        if left == right {
            let end = next_grapheme(&self.text, i);
            self.set_selection(i..end);
        } else {
            self.set_selection(left..right);
        }
    }

    /// Seleciona a linha inteira de `index`, com a quebra.
    pub fn select_line_at(&mut self, index: usize) {
        let s = self.line_start(index.min(self.text.len()));
        let e = self.line_end(s);
        self.set_selection(s..(e + 1).min(self.text.len()));
    }

    /// Bytes da palavra que termina no cursor (base do autocompletar).
    pub fn word_before_caret(&self) -> std::ops::Range<usize> {
        let i = self.caret;
        let start = self.text[..i].char_indices().rev().take_while(|(_, c)| self.language.word_char(*c)).last().map_or(i, |(b, _)| b);
        start..i
    }

    /// Par de `()[]{}` ao lado do cursor (antes dele ou sob ele) e o seu par, fora de
    /// strings e comentários. Busca até `LIMIT` bytes.
    pub fn bracket_pair(&self) -> Option<(usize, usize)> {
        const LIMIT: usize = 64 * 1024;
        let snap = self.snapshot();
        let toks = snap.tokens();
        let b = self.text.as_bytes();
        let quiet = |i: usize, t: &super::highlight::Token| {
            (t.start as usize) <= i
                && i < t.end as usize
                && matches!(t.kind, TokenKind::String | TokenKind::Comment | TokenKind::QuotedIdentifier)
        };
        let inside = |i: usize| {
            let k = toks.partition_point(|t| (t.end as usize) <= i);
            toks.get(k).is_some_and(|t| quiet(i, t))
        };
        let pairs = [(b'(', b')'), (b'[', b']'), (b'{', b'}')];
        let at = [self.caret.checked_sub(1), Some(self.caret)].into_iter().flatten().find(|&i| {
            b.get(i).is_some_and(|c| pairs.iter().any(|(o, cl)| o == c || cl == c)) && !inside(i)
        })?;
        let c = b[at];
        let (open, close, forward) = pairs.iter().find_map(|&(o, cl)| (o == c).then_some((o, cl, true)).or((cl == c).then_some((o, cl, false))))?;
        let mut depth = 0usize;
        let mut i = at;
        for _ in 0..LIMIT {
            if (forward && i + 1 >= b.len()) || (!forward && i == 0) {
                return None;
            }
            i = if forward { i + 1 } else { i - 1 };
            let x = b[i];
            if x != open && x != close || inside(i) {
                continue;
            }
            if (x == open) == forward {
                depth += 1;
            } else if depth == 0 {
                return Some((at, i));
            } else {
                depth -= 1;
            }
        }
        None
    }
}
