//! Teclado da text area e do editor rico. Ctrl é o Command no macOS.
//!
//! | Tecla | Ação |
//! |---|---|
//! | setas, Home/End, PageUp/PageDown (+Shift seleciona) | mover pelas linhas visuais |
//! | Ctrl+setas / Ctrl+Backspace / Ctrl+Delete | por palavra |
//! | Ctrl+Home/End | começo/fim do texto |
//! | Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y | desfazer / refazer |
//! | Ctrl+A/C/X/V | selecionar tudo, copiar, recortar, colar |
//! | **Só no rico:** Ctrl+B/I/U, Ctrl+Shift+X, Ctrl+E | negrito, itálico, sublinhado, riscado, código |
//! | Ctrl+Alt+1/2/3, Ctrl+Alt+0 | título 1-3, parágrafo |
//! | Ctrl+Shift+7/8/9 | lista numerada, com marcadores, de tarefas |
//! | Ctrl+Shift+L/E/R | alinhar à esquerda / centro / direita |
//! | Ctrl+\ | limpar formatação |
//! | Tab / Shift+Tab | recuar itens de lista |
//!
//! Ctrl+Enter, Escape e Tab fora de listas sobem para os pais.
use super::doc::{Align, BlockKind, Mark};
use super::state::RichTextState;
use crate::input::{Key, KeyEvent};
use crate::text_input::{Clipboard, InputOutcome};

/// VK de `\` (OEM_5).
const VK_BACKSLASH: u32 = 0xDC;

fn edited(changed: bool) -> InputOutcome {
    if changed { InputOutcome::Edited } else { InputOutcome::Moved }
}

impl RichTextState {
    /// Aplica uma tecla. `rich` liga formatação e blocos.
    pub fn handle_key(&mut self, ev: &KeyEvent, clip: &mut dyn Clipboard, rich: bool) -> InputOutcome {
        let (ctrl, shift, alt) = (ev.mods.ctrl, ev.mods.shift, ev.mods.alt);
        if rich && ctrl
            && let Some(out) = self.format_key(ev) {
                return out;
            }
        match ev.key {
            Key::Left => self.move_left(ctrl || alt, shift),
            Key::Right => self.move_right(ctrl || alt, shift),
            Key::Up if !ctrl && !alt => self.move_lines(-1, shift),
            Key::Down if !ctrl && !alt => self.move_lines(1, shift),
            Key::Home if ctrl => self.set_caret(0, shift),
            Key::End if ctrl => self.set_caret(self.text().len(), shift),
            Key::Home => self.move_home(shift),
            Key::End => self.move_end(shift),
            Key::PageUp => self.move_lines(-self.page_lines(), shift),
            Key::PageDown => self.move_lines(self.page_lines(), shift),
            Key::Backspace => return edited(self.backspace(ctrl || alt, rich)),
            Key::Delete => return edited(self.delete(ctrl || alt)),
            Key::Enter if !ctrl && !alt => return edited(self.newline(rich)),
            Key::Tab if !ctrl && !alt => {
                return if self.tab(shift, rich) { InputOutcome::Edited } else { InputOutcome::Ignored };
            }
            Key::Char('z') if ctrl && !alt => return edited(if shift { self.redo() } else { self.undo() }),
            Key::Char('y') if ctrl && !alt && !shift => return edited(self.redo()),
            _ if ev.command('a') => self.select_all(),
            _ if ev.command('c') => self.copy(clip),
            _ if ev.command('x') => return edited(self.cut(clip)),
            _ if ev.command('v') => return edited(self.paste(clip, rich)),
            _ => return InputOutcome::Ignored,
        }
        InputOutcome::Moved
    }

    /// Atalhos de formatação (com Ctrl). `None` = não é atalho daqui.
    fn format_key(&mut self, ev: &KeyEvent) -> Option<InputOutcome> {
        let (shift, alt) = (ev.mods.shift, ev.mods.alt);
        let changed = match ev.key {
            Key::Char('b') if !shift && !alt => self.toggle_mark(Mark::Bold),
            Key::Char('i') if !shift && !alt => self.toggle_mark(Mark::Italic),
            Key::Char('u') if !shift && !alt => self.toggle_mark(Mark::Underline),
            Key::Char('x') if shift && !alt => self.toggle_mark(Mark::Strike),
            Key::Char('e') if !shift && !alt => self.toggle_mark(Mark::Code),
            Key::Char(c @ '0'..='3') if alt && !shift => {
                let kind = if c == '0' { BlockKind::Paragraph } else { BlockKind::Heading(c as u8 - b'0') };
                if kind == BlockKind::Paragraph { self.set_block_kind(kind) } else { self.toggle_block(kind) }
            }
            Key::Char('7') if shift && !alt => self.toggle_block(BlockKind::Numbered),
            Key::Char('8') if shift && !alt => self.toggle_block(BlockKind::Bullet),
            Key::Char('9') if shift && !alt => self.toggle_block(BlockKind::Todo(false)),
            Key::Char('l') if shift && !alt => self.set_align(Align::Left),
            Key::Char('e') if shift && !alt => self.set_align(Align::Center),
            Key::Char('r') if shift && !alt => self.set_align(Align::Right),
            Key::Other(VK_BACKSLASH) if !alt => self.clear_formatting(),
            _ => return None,
        };
        Some(edited(changed))
    }

    /// Caractere digitado (evento CHAR); controles são ignorados.
    pub fn handle_char(&mut self, c: char, rich: bool) -> InputOutcome {
        if c.is_control() {
            return InputOutcome::Ignored;
        }
        if self.type_char(c, rich) { InputOutcome::Edited } else { InputOutcome::Ignored }
    }
}
