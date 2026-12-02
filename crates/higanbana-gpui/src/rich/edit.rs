//! Movimento e edição: setas pelas linhas visuais (com o layout da última pintura),
//! Enter/Backspace que entendem listas, atalhos de markdown ao digitar e área de
//! transferência que preserva a formatação entre editores do app.
use super::doc::{Attrs, Block, BlockKind, Fragment, Mark};
use super::state::{EditKind, RichTextState};
use crate::text_input::nav::{next_grapheme, next_word, prev_grapheme, prev_word};
use crate::text_input::Clipboard;
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// Último pedaço copiado com formatação; vale se a área de transferência ainda
    /// tiver o mesmo texto na hora de colar.
    static RICH_CLIP: RefCell<Option<Fragment>> = const { RefCell::new(None) };
}

/// Prefixo digitado no começo de um parágrafo + espaço que vira bloco.
fn shortcut_block(prefix: &str) -> Option<BlockKind> {
    Some(match prefix {
        "#" => BlockKind::Heading(1),
        "##" => BlockKind::Heading(2),
        "###" => BlockKind::Heading(3),
        "-" | "*" | "+" => BlockKind::Bullet,
        ">" => BlockKind::Quote,
        "[]" | "[ ]" => BlockKind::Todo(false),
        "[x]" | "[X]" => BlockKind::Todo(true),
        "```" => BlockKind::CodeBlock,
        p if p.len() >= 2 && p.ends_with('.') && p[..p.len() - 1].bytes().all(|b| b.is_ascii_digit()) => BlockKind::Numbered,
        _ => return None,
    })
}

/// Marcas de markdown em linha, da mais longa para a mais curta.
const INLINE: [(&str, Mark); 5] = [("**", Mark::Bold), ("~~", Mark::Strike), ("`", Mark::Code), ("*", Mark::Italic), ("_", Mark::Italic)];

impl RichTextState {
    fn layout(&self) -> Option<Rc<super::layout::FlowLayout>> {
        let v = self.view.borrow();
        v.layout.clone().filter(|l| l.version == self.doc.version)
    }

    // ---- movimento ----

    pub fn move_left(&mut self, word: bool, extend: bool) {
        let sel = self.selection();
        let to = if !sel.is_empty() && !extend {
            sel.start
        } else if word {
            prev_word(self.text(), self.caret())
        } else {
            prev_grapheme(self.text(), self.caret())
        };
        self.set_caret(to, extend);
    }

    pub fn move_right(&mut self, word: bool, extend: bool) {
        let sel = self.selection();
        let to = if !sel.is_empty() && !extend {
            sel.end
        } else if word {
            next_word(self.text(), self.caret())
        } else {
            next_grapheme(self.text(), self.caret())
        };
        self.set_caret(to, extend);
    }

    /// Sobe/desce `delta` linhas visuais mantendo a coluna (x) desejada.
    pub fn move_lines(&mut self, delta: isize, extend: bool) {
        let Some(l) = self.layout() else {
            // Sem layout ainda: pula de parágrafo.
            let p = self.doc.para_of(self.caret()) as isize + delta.signum();
            let to = if p < 0 { 0 } else if p as usize >= self.doc.para_count() { self.text().len() } else { self.doc.starts[p as usize] };
            self.set_caret(to, extend);
            return;
        };
        let goal = self.goal_x.unwrap_or_else(|| l.caret(self.text(), self.caret()).0);
        let to = l.vertical(self.text(), self.caret(), goal, delta).unwrap_or(if delta < 0 { 0 } else { self.text().len() });
        self.set_caret(to, extend);
        self.goal_x = Some(goal);
    }

    /// Linhas por página (altura visível / altura da linha do cursor).
    pub(crate) fn page_lines(&self) -> isize {
        let v = self.view.borrow();
        let Some(l) = v.layout.as_ref().filter(|l| l.version == self.doc.version) else { return 10 };
        let (_, _, h) = l.caret(self.text(), self.caret());
        ((v.view_h / h.max(1.0)).floor() as isize - 1).max(1)
    }

    pub fn move_home(&mut self, extend: bool) {
        let to = match self.layout() {
            Some(l) => l.line_bounds(self.text(), self.caret()).start,
            None => self.doc.para_range(self.doc.para_of(self.caret())).start,
        };
        self.set_caret(to, extend);
    }

    pub fn move_end(&mut self, extend: bool) {
        let to = match self.layout() {
            Some(l) => l.line_bounds(self.text(), self.caret()).end,
            None => self.doc.para_range(self.doc.para_of(self.caret())).end,
        };
        self.set_caret(to, extend);
    }

    pub fn select_word_at(&mut self, i: usize) {
        let t = self.text();
        let i = i.min(t.len());
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let start = t[..i].char_indices().rev().take_while(|(_, c)| word(*c)).last().map_or(i, |(b, _)| b);
        let end = t[i..].char_indices().find(|(_, c)| !word(*c)).map_or(t.len(), |(b, _)| i + b);
        if start == end {
            let e = next_grapheme(t, i);
            self.set_selection(i..e);
        } else {
            self.set_selection(start..end);
        }
    }

    /// Seleciona o parágrafo inteiro sob `i`.
    pub fn select_para_at(&mut self, i: usize) {
        let r = self.doc.para_range(self.doc.para_of(i));
        self.set_selection(r);
    }

    // ---- edição ----

    pub fn insert(&mut self, s: &str) -> bool {
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        let ok = self.replace(self.selection(), &s, EditKind::Other);
        self.seal();
        ok
    }

    /// Caractere digitado. No modo rico, `rich` liga os atalhos de markdown.
    pub fn type_char(&mut self, c: char, rich: bool) -> bool {
        let mut buf = [0u8; 4];
        if !self.replace(self.selection(), c.encode_utf8(&mut buf), EditKind::Typing) {
            return false;
        }
        if rich {
            if c == ' ' {
                self.block_shortcut();
            } else if "*~`_".contains(c) {
                self.inline_shortcut();
            }
        }
        true
    }

    /// `# ` / `- ` / `1. ` / `> ` / `[] ` / "```" no começo de um parágrafo comum viram bloco.
    fn block_shortcut(&mut self) -> bool {
        let caret = self.caret();
        let p = self.doc.para_of(caret);
        let r = self.doc.para_range(p);
        let b = self.doc.blocks[p];
        if b.kind != BlockKind::Paragraph || caret < r.start + 2 {
            return false;
        }
        let prefix = &self.text()[r.start..caret - 1];
        let Some(kind) = shortcut_block(prefix) else { return false };
        let cut = r.start..caret;
        self.seal();
        self.record(EditKind::Other);
        let d = Rc::make_mut(&mut self.doc);
        d.replace(cut.clone(), "", &Attrs::default());
        d.set_block(p, Block { kind, ..b });
        self.set_caret(cut.start, false);
        self.seal();
        true
    }

    /// `**negrito**`, `*itálico*`, `~~riscado~~`, `` `código` `` ao fechar a marca.
    fn inline_shortcut(&mut self) -> bool {
        let caret = self.caret();
        let p = self.doc.para_of(caret);
        let start = self.doc.para_range(p).start;
        if self.doc.blocks[p].kind == BlockKind::CodeBlock {
            return false;
        }
        let before = &self.text()[start..caret];
        for (m, mark) in INLINE {
            let Some(body_end) = before.strip_suffix(m).map(str::len) else { continue };
            // `*` sozinho não pode ser a metade de um `**`.
            if m.len() == 1 && before[..body_end].ends_with(m) {
                continue;
            }
            let Some(open) = before[..body_end].rfind(m) else { continue };
            if m.len() == 1 && open > 0 && before[..open].ends_with(m) {
                continue;
            }
            let body = &before[open + m.len()..body_end];
            if body.is_empty() || body.starts_with(' ') || body.ends_with(' ') {
                continue;
            }
            // Abre no começo ou depois de espaço/pontuação (evita `a*b*c` virar itálico com `_`).
            if m == "_" && open > 0 && before[..open].chars().last().is_some_and(char::is_alphanumeric) {
                continue;
            }
            let (o, b) = (start + open, start + body_end);
            let ml = m.len();
            self.seal();
            self.record(EditKind::Other);
            let d = Rc::make_mut(&mut self.doc);
            d.replace(b..b + ml, "", &Attrs::default());
            d.replace(o..o + ml, "", &Attrs::default());
            d.set_attrs(o..b - ml, |a| mark.set(a, true));
            self.set_caret(b - ml, false);
            // Continua digitando sem a marca.
            let mut after = self.doc.attrs_at(b - ml);
            mark.set(&mut after, false);
            self.pending_attrs(after);
            self.seal();
            return true;
        }
        false
    }

    /// Enter. No modo rico: em item vazio de lista/citação sai do bloco (ou desce um nível).
    pub fn newline(&mut self, rich: bool) -> bool {
        if rich && !self.has_selection() {
            let p = self.doc.para_of(self.caret());
            let r = self.doc.para_range(p);
            let b = self.doc.blocks[p];
            let empty = r.is_empty();
            let last_code = b.kind == BlockKind::CodeBlock && self.doc.blocks.get(p + 1).is_none_or(|n| n.kind != BlockKind::CodeBlock);
            if empty && (b.kind.is_list() || b.kind == BlockKind::Quote || last_code) && !self.is_read_only() {
                return if b.indent > 0 && b.kind.is_list() { self.outdent() } else { self.set_block_kind(BlockKind::Paragraph) };
            }
        }
        let ok = self.replace(self.selection(), "\n", EditKind::Other);
        self.seal();
        ok
    }

    /// Backspace. No começo de um bloco especial (rico), primeiro desfaz o bloco.
    pub fn backspace(&mut self, word: bool, rich: bool) -> bool {
        let sel = self.selection();
        if !sel.is_empty() {
            return self.replace(sel, "", EditKind::Deleting);
        }
        let c = self.caret();
        if rich {
            let p = self.doc.para_of(c);
            let b = self.doc.blocks[p];
            if c == self.doc.starts[p] && (b.kind != BlockKind::Paragraph || b.indent > 0) && !self.is_read_only() {
                return if b.kind.is_list() && b.indent > 0 { self.outdent() } else { self.set_block(p, Block { kind: BlockKind::Paragraph, indent: 0, ..b }) };
            }
        }
        if c == 0 {
            return false;
        }
        let from = if word { prev_word(self.text(), c) } else { prev_grapheme(self.text(), c) };
        self.replace(from..c, "", EditKind::Deleting)
    }

    pub fn delete(&mut self, word: bool) -> bool {
        let sel = self.selection();
        if !sel.is_empty() {
            return self.replace(sel, "", EditKind::Deleting);
        }
        let c = self.caret();
        if c >= self.text().len() {
            return false;
        }
        let to = if word { next_word(self.text(), c) } else { next_grapheme(self.text(), c) };
        self.replace(c..to, "", EditKind::Deleting)
    }

    pub(crate) fn set_block(&mut self, p: usize, b: Block) -> bool {
        self.mutate(|d| d.set_block(p, b))
    }

    pub(crate) fn pending_attrs(&mut self, a: Attrs) {
        self.set_pending(Some(a));
    }

    /// Tab: recua itens de lista; em bloco de código insere espaços. `false` = não tratou
    /// (o foco segue para o próximo campo).
    pub fn tab(&mut self, outdent: bool, rich: bool) -> bool {
        if !rich {
            return false;
        }
        let b = self.block();
        if b.kind.is_list() || b.indent > 0 && outdent {
            return if outdent { self.outdent() } else { self.indent() };
        }
        if b.kind == BlockKind::CodeBlock && !outdent {
            let ok = self.replace(self.selection(), "    ", EditKind::Other);
            self.seal();
            return ok;
        }
        false
    }

    // ---- área de transferência ----

    pub fn copy(&self, clip: &mut dyn Clipboard) {
        let sel = self.selection();
        if sel.is_empty() {
            return;
        }
        clip.set_text(&self.text()[sel.clone()]);
        let f = self.fragment(sel);
        RICH_CLIP.with(|c| *c.borrow_mut() = Some(f));
    }

    pub fn cut(&mut self, clip: &mut dyn Clipboard) -> bool {
        if self.is_read_only() || !self.has_selection() {
            return false;
        }
        self.copy(clip);
        let ok = self.replace(self.selection(), "", EditKind::Other);
        self.seal();
        ok
    }

    /// Cola. No modo rico, se a área de transferência ainda tem o que foi copiado
    /// daqui, cola com a formatação.
    pub fn paste(&mut self, clip: &mut dyn Clipboard, rich: bool) -> bool {
        let Some(text) = clip.get_text() else { return false };
        if rich {
            let frag = RICH_CLIP.with(|c| c.borrow().clone()).filter(|f| f.text.replace("\r\n", "\n") == text.replace("\r\n", "\n"));
            if let Some(f) = frag {
                return self.insert_fragment(&f);
            }
        }
        self.insert(&text)
    }
}
