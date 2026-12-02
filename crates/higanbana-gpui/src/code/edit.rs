//! Edição: digitar (pares automáticos), Enter com indentação, apagar, Tab/Shift+Tab
//! em blocos, comentar linhas, mover/duplicar/apagar linhas e área de transferência.
use super::state::{CodeEditorState, EditKind};
use crate::text_input::nav::{next_grapheme, next_word, prev_word};
use crate::text_input::Clipboard;
use std::ops::Range;

/// Mudança no começo de uma linha do bloco: em `offset` (bytes da linha) tira `remove`
/// e põe `insert`.
struct LineEdit {
    offset: usize,
    remove: usize,
    insert: String,
}

impl CodeEditorState {
    /// Uma unidade de indentação (espaços ou tab).
    pub(crate) fn indent_unit(&self) -> String {
        if self.config.insert_spaces { " ".repeat(self.config.tab_size) } else { "\t".into() }
    }

    /// Substitui a seleção por `s` (quebras `\r\n` viram `\n`). Para colar e comandos.
    pub fn insert(&mut self, s: &str) {
        if self.read_only {
            return;
        }
        let clean;
        let s = if s.contains('\r') {
            clean = s.replace("\r\n", "\n").replace('\r', "\n");
            clean.as_str()
        } else {
            s
        };
        let r = self.selection();
        let end = r.start + s.len();
        self.history.seal();
        self.replace(r, s, EditKind::Other, (end, end));
        self.history.seal();
    }

    /// Caractere digitado, com pares automáticos: abre `(` → `()`, pula o `)` já
    /// existente e envolve a seleção.
    pub fn type_char(&mut self, c: char) -> bool {
        if self.read_only || c.is_control() {
            return false;
        }
        let r = self.selection();
        let next = self.text[r.end..].chars().next();
        let prev = self.text[..r.start].chars().next_back();
        let pair = self.language.pairs().iter().copied().find(|(o, _)| *o == c);
        let closes = self.language.pairs().iter().any(|(_, cl)| *cl == c);
        if self.config.auto_close && r.is_empty() && closes && next == Some(c) {
            // Pula o fechamento que já está ali (o par foi aberto antes).
            self.set_caret(r.end + c.len_utf8(), false);
            return true;
        }
        let mut buf = [0u8; 4];
        let typed = c.encode_utf8(&mut buf);
        if let (true, Some((open, close))) = (self.config.auto_close, pair) {
            if !r.is_empty() {
                let inner = self.text[r.clone()].to_owned();
                let wrapped = format!("{open}{inner}{close}");
                let a = r.start + open.len_utf8();
                self.replace(r, &wrapped, EditKind::Other, (a + inner.len(), a));
                self.history.seal();
                return true;
            }
            let symmetric = open == close;
            let word = |ch: char| self.language.word_char(ch);
            let free_after = next.is_none_or(|n| n.is_whitespace() || self.language.pairs().iter().any(|(_, cl)| *cl == n) || ",;".contains(n));
            let free_before = !symmetric || prev.is_none_or(|p| !word(p) && p != open);
            if free_after && free_before {
                let both = format!("{open}{close}");
                let at = r.start + open.len_utf8();
                self.replace(r, &both, EditKind::Typing, (at, at));
                return true;
            }
        }
        let end = r.start + typed.len();
        let kind = if r.is_empty() { EditKind::Typing } else { EditKind::Other };
        self.replace(r, typed, kind, (end, end));
        true
    }

    /// Enter: quebra repetindo a indentação; depois de `(`/`[`/`{` abre um nível e,
    /// se o fechamento vem logo em seguida, o leva para a linha de baixo.
    pub fn newline(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let r = self.selection();
        let start = self.line_start(r.start);
        let indent: String = self.text[start..r.start].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        if !self.config.auto_indent {
            self.replace(r.clone(), "\n", EditKind::Other, (r.start + 1, r.start + 1));
            self.history.seal();
            return true;
        }
        let before = self.text[start..r.start].trim_end().chars().next_back();
        let after = self.text[r.end..].chars().next();
        let opener = before.and_then(|b| [('(', ')'), ('[', ']'), ('{', '}')].into_iter().find(|(o, _)| *o == b));
        let (with, caret) = match opener {
            Some((_, close)) if after == Some(close) => {
                let inner = format!("\n{indent}{}", self.indent_unit());
                let caret = r.start + inner.len();
                (format!("{inner}\n{indent}"), caret)
            }
            Some(_) => {
                let s = format!("\n{indent}{}", self.indent_unit());
                let caret = r.start + s.len();
                (s, caret)
            }
            None => {
                let s = format!("\n{indent}");
                let caret = r.start + s.len();
                (s, caret)
            }
        };
        self.history.seal();
        self.replace(r, &with, EditKind::Other, (caret, caret));
        self.history.seal();
        true
    }

    /// Backspace (`word` = palavra). Apaga o par vazio `(|)` inteiro e, na indentação
    /// feita de espaços, volta até a parada de tab anterior.
    pub fn backspace(&mut self, word: bool) -> bool {
        if self.read_only {
            return false;
        }
        if self.has_selection() {
            let r = self.selection();
            self.replace(r.clone(), "", EditKind::Other, (r.start, r.start));
            self.history.seal();
            return true;
        }
        let i = self.caret;
        if i == 0 {
            return false;
        }
        let from = if word {
            prev_word(&self.text, i)
        } else {
            let prev = self.text[..i].chars().next_back().expect("i > 0");
            let next = self.text[i..].chars().next();
            let start = self.line_start(i);
            let lead = &self.text[start..i];
            if self.config.auto_close && self.language.pairs().iter().any(|(o, c)| *o == prev && Some(*c) == next) {
                // Par vazio: apaga os dois.
                let to = i + next.map_or(0, char::len_utf8);
                let at = i - prev.len_utf8();
                self.replace(at..to, "", EditKind::Deleting, (at, at));
                return true;
            }
            if self.config.insert_spaces && !lead.is_empty() && lead.bytes().all(|b| b == b' ') {
                let tab = self.config.tab_size;
                let col = lead.len();
                i - (col - (col - 1) / tab * tab)
            } else {
                i - prev.len_utf8()
            }
        };
        self.replace(from..i, "", EditKind::Deleting, (from, from));
        true
    }

    /// Delete (`word` = palavra), por grafema.
    pub fn delete(&mut self, word: bool) -> bool {
        if self.read_only {
            return false;
        }
        if self.has_selection() {
            return self.backspace(false);
        }
        let i = self.caret;
        if i >= self.text.len() {
            return false;
        }
        let to = if word { next_word(&self.text, i) } else { next_grapheme(&self.text, i) };
        self.replace(i..to, "", EditKind::Deleting, (i, i));
        true
    }

    /// Linhas tocadas pela seleção: `(início da primeira, fim da última)`. Seleção que
    /// termina na coluna 0 não inclui aquela linha.
    pub(crate) fn selected_lines(&self) -> Range<usize> {
        let r = self.selection();
        let mut end = r.end;
        if r.end > r.start && self.line_start(r.end) == r.end {
            end -= 1;
        }
        self.line_start(r.start)..self.line_end(end)
    }

    /// Aplica `f` a cada linha do bloco selecionado numa troca só, levando o cursor
    /// e a âncora junto com o texto.
    fn edit_lines(&mut self, f: impl Fn(&str) -> Option<LineEdit>) -> bool {
        let block = self.selected_lines();
        let old = self.text[block.clone()].to_owned();
        let mut new = String::with_capacity(old.len() + 16);
        // (início antigo da linha, edição) para remapear posições.
        let mut edits: Vec<(usize, LineEdit)> = Vec::new();
        let mut at = block.start;
        for (k, line) in old.split('\n').enumerate() {
            if k > 0 {
                new.push('\n');
            }
            match f(line) {
                Some(e) => {
                    new.push_str(&line[..e.offset]);
                    new.push_str(&e.insert);
                    new.push_str(&line[e.offset + e.remove..]);
                    edits.push((at, e));
                }
                None => new.push_str(line),
            }
            at += line.len() + 1;
        }
        if new == old {
            return false;
        }
        let map = |p: usize| {
            let mut shift: isize = 0;
            for (start, e) in &edits {
                let o = start + e.offset;
                if p < o {
                    break;
                }
                let delta = e.insert.len() as isize - e.remove as isize;
                if p >= o + e.remove {
                    shift += delta;
                } else {
                    return (o as isize + shift + e.insert.len() as isize) as usize;
                }
            }
            (p as isize + shift) as usize
        };
        let sel = (map(self.caret), map(self.anchor));
        self.history.seal();
        self.replace(block, &new, EditKind::Other, sel);
        self.history.seal();
        true
    }

    /// Tab: com seleção de várias linhas indenta o bloco; senão insere até a próxima parada.
    pub fn indent(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        if self.selected_text().contains('\n') {
            let unit = self.indent_unit();
            return self.edit_lines(|line| (!line.trim().is_empty()).then(|| LineEdit { offset: 0, remove: 0, insert: unit.clone() }));
        }
        let ins = if self.config.insert_spaces {
            let r = self.selection();
            let tab = self.config.tab_size;
            " ".repeat(tab - self.visual_col(r.start) % tab)
        } else {
            "\t".into()
        };
        let r = self.selection();
        let end = r.start + ins.len();
        self.replace(r, &ins, EditKind::Typing, (end, end));
        true
    }

    /// Shift+Tab: tira um nível de indentação de cada linha selecionada.
    pub fn outdent(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let tab = self.config.tab_size;
        self.edit_lines(|line| {
            let remove = if line.starts_with('\t') { 1 } else { line.bytes().take(tab).take_while(|b| *b == b' ').count() };
            (remove > 0).then(|| LineEdit { offset: 0, remove, insert: String::new() })
        })
    }

    /// Ctrl+/: comenta as linhas (na menor indentação) ou tira o comentário se todas
    /// já têm. Sem comentário de linha na linguagem, não faz nada.
    pub fn toggle_comment(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let Some(prefix) = self.language.line_comment().map(str::to_owned) else { return false };
        let block = self.selected_lines();
        let lines: Vec<&str> = self.text[block].split('\n').collect();
        let filled: Vec<&&str> = lines.iter().filter(|l| !l.trim().is_empty()).collect();
        let all = !filled.is_empty() && filled.iter().all(|l| l.trim_start().starts_with(&prefix));
        let indent = filled.iter().map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
        if all {
            self.edit_lines(|line| {
                let lead = line.len() - line.trim_start().len();
                let rest = &line[lead..];
                rest.starts_with(&prefix).then(|| {
                    let space = usize::from(rest[prefix.len()..].starts_with(' '));
                    LineEdit { offset: lead, remove: prefix.len() + space, insert: String::new() }
                })
            })
        } else {
            let ins = format!("{prefix} ");
            let blank_only = filled.is_empty();
            self.edit_lines(|line| (blank_only || !line.trim().is_empty()).then(|| LineEdit { offset: indent.min(line.len()), remove: 0, insert: ins.clone() }))
        }
    }

    /// Alt+↑/↓: move as linhas selecionadas uma posição.
    pub fn move_selected_lines(&mut self, up: bool) -> bool {
        if self.read_only {
            return false;
        }
        let block = self.selected_lines();
        let (caret, anchor) = (self.caret, self.anchor);
        if up {
            if block.start == 0 {
                return false;
            }
            let prev = self.line_start(block.start - 1);
            let above = self.text[prev..block.start - 1].to_owned();
            let body = self.text[block.clone()].to_owned();
            let d = above.len() + 1;
            let with = format!("{body}\n{above}");
            self.history.seal();
            self.replace(prev..block.end, &with, EditKind::Other, (caret - d, anchor - d));
        } else {
            if block.end >= self.text.len() {
                return false;
            }
            let next_end = self.line_end(block.end + 1);
            let below = self.text[block.end + 1..next_end].to_owned();
            let body = self.text[block.clone()].to_owned();
            let d = below.len() + 1;
            let with = format!("{below}\n{body}");
            self.history.seal();
            self.replace(block.start..next_end, &with, EditKind::Other, (caret + d, anchor + d));
        }
        self.history.seal();
        true
    }

    /// Alt+Shift+↑/↓: duplica as linhas selecionadas (o cursor vai para a cópia de baixo
    /// ao descer).
    pub fn duplicate_lines(&mut self, down: bool) -> bool {
        if self.read_only {
            return false;
        }
        let block = self.selected_lines();
        let body = self.text[block.clone()].to_owned();
        let d = if down { body.len() + 1 } else { 0 };
        let with = format!("{body}\n{body}");
        let sel = (self.caret + d, self.anchor + d);
        self.history.seal();
        self.replace(block, &with, EditKind::Other, sel);
        self.history.seal();
        true
    }

    /// Ctrl+Shift+K: apaga as linhas selecionadas.
    pub fn delete_lines(&mut self) -> bool {
        if self.read_only || self.text.is_empty() {
            return false;
        }
        let block = self.selected_lines();
        let r = if block.end < self.text.len() {
            block.start..block.end + 1
        } else {
            block.start.saturating_sub(usize::from(block.start > 0))..block.end
        };
        let at = r.start.min(self.text.len() - r.len());
        self.history.seal();
        self.replace(r, "", EditKind::Other, (at, at));
        self.history.seal();
        let s = self.line_start(self.caret.min(self.text.len()));
        self.set_caret(s, false);
        true
    }

    /// Ctrl+C: copia a seleção. `false` se não havia.
    pub fn copy(&self, clip: &mut dyn Clipboard) -> bool {
        if !self.has_selection() {
            return false;
        }
        clip.set_text(self.selected_text());
        true
    }

    pub fn cut(&mut self, clip: &mut dyn Clipboard) -> bool {
        if self.read_only || !self.copy(clip) {
            return false;
        }
        self.backspace(false)
    }

    pub fn paste(&mut self, clip: &mut dyn Clipboard) -> bool {
        match clip.get_text() {
            Some(t) if !t.is_empty() && !self.read_only => {
                self.insert(&t);
                true
            }
            _ => false,
        }
    }
}
