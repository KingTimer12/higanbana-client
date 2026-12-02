//! Teclado padrão do editor. Ctrl é o Command no macOS (o core entrega assim).
//!
//! | Tecla | Ação |
//! |---|---|
//! | setas, Home/End, PageUp/PageDown (+Shift seleciona) | mover |
//! | Ctrl+setas / Ctrl+Backspace / Ctrl+Delete | por palavra |
//! | Ctrl+Home/End | começo/fim do texto |
//! | Tab / Shift+Tab | indentar / desindentar |
//! | Enter | nova linha com indentação |
//! | Ctrl+/ | comentar linhas |
//! | Alt+↑/↓, Alt+Shift+↑/↓ | mover / duplicar linhas |
//! | Ctrl+Shift+K | apagar linhas |
//! | Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y | desfazer / refazer |
//! | Ctrl+A/C/X/V | selecionar tudo, copiar, recortar, colar |
//!
//! Ctrl+Enter, Alt+Enter, Escape e o resto ficam sem tratar e sobem para os pais.
use super::state::CodeEditorState;
use crate::input::{Key, KeyEvent};
use crate::text_input::{Clipboard, InputOutcome};

/// VK de `/` (OEM_2) nos dois sistemas.
pub(crate) const VK_SLASH: u32 = 0xBF;

fn edited(changed: bool) -> InputOutcome {
    if changed { InputOutcome::Edited } else { InputOutcome::Moved }
}

impl CodeEditorState {
    /// Aplica uma tecla. `page` = linhas visíveis (PageUp/PageDown).
    pub fn handle_key(&mut self, ev: &KeyEvent, clip: &mut dyn Clipboard, page: usize) -> InputOutcome {
        let (ctrl, shift, alt) = (ev.mods.ctrl, ev.mods.shift, ev.mods.alt);
        let page = page.max(1) as isize;
        match ev.key {
            Key::Left => self.move_left(ctrl || alt, shift),
            Key::Right => self.move_right(ctrl || alt, shift),
            Key::Up | Key::Down if alt && !ctrl => {
                let up = ev.key == Key::Up;
                return edited(if shift { self.duplicate_lines(!up) } else { self.move_selected_lines(up) });
            }
            Key::Up if !ctrl => self.move_lines(-1, shift),
            Key::Down if !ctrl => self.move_lines(1, shift),
            Key::Home if ctrl => self.move_doc_start(shift),
            Key::End if ctrl => self.move_doc_end(shift),
            Key::Home => self.move_home(shift),
            Key::End => self.move_end(shift),
            Key::PageUp => self.move_lines(-page, shift),
            Key::PageDown => self.move_lines(page, shift),
            Key::Backspace => return edited(self.backspace(ctrl || alt)),
            Key::Delete => return edited(self.delete(ctrl || alt)),
            Key::Enter if !ctrl && !alt => return edited(self.newline()),
            Key::Tab if !ctrl && !alt => return edited(if shift { self.outdent() } else { self.indent() }),
            Key::Other(VK_SLASH) if ctrl && !alt => return edited(self.toggle_comment()),
            Key::Char('k') if ctrl && shift && !alt => return edited(self.delete_lines()),
            Key::Char('z') if ctrl && !alt => return edited(if shift { self.redo() } else { self.undo() }),
            Key::Char('y') if ctrl && !alt && !shift => return edited(self.redo()),
            _ if ev.command('a') => self.select_all(),
            _ if ev.command('c') => {
                self.copy(clip);
            }
            _ if ev.command('x') => return edited(self.cut(clip)),
            _ if ev.command('v') => return edited(self.paste(clip)),
            _ => return InputOutcome::Ignored,
        }
        InputOutcome::Moved
    }

    /// Caractere digitado (evento CHAR). Controles são ignorados (Enter e Tab vêm
    /// por `handle_key`).
    pub fn handle_char(&mut self, c: char) -> InputOutcome {
        if c.is_control() {
            return InputOutcome::Ignored;
        }
        if self.type_char(c) { InputOutcome::Edited } else { InputOutcome::Ignored }
    }
}
