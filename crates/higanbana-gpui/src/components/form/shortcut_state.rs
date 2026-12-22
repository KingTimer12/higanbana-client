//! Estado puro do `ShortcutRecorder`: gravar o próximo atalho (com modificador, ou F1..F24),
//! limpar e cancelar.
use crate::input::{Key, KeyEvent, Keystroke};

/// Atalho gravado e se está esperando a próxima combinação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShortcutRecorderState {
    pub value: Option<Keystroke>,
    pub recording: bool,
}

/// O que uma tecla fez com o estado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordOutcome {
    /// Nada mudou (tecla sem modificador, só modificador, ou fora da gravação).
    Ignored,
    /// Enter/Espaço começou a gravar.
    Started,
    /// Escape parou a gravação sem mudar o valor.
    Cancelled,
    /// Backspace/Delete apagou o atalho.
    Cleared,
    /// Combinação com Ctrl/Alt/Cmd (ou F1..F24) capturada; a gravação parou. O valor **não** muda aqui:
    /// quem chama confere conflitos e usa [`ShortcutRecorderState::set`].
    Recorded(Keystroke),
}

impl ShortcutRecorderState {
    pub fn new(value: Option<Keystroke>) -> Self {
        Self { value, recording: false }
    }

    /// Passa a esperar a próxima combinação.
    pub fn start(&mut self) {
        self.recording = true;
    }

    pub fn set(&mut self, value: Option<Keystroke>) {
        self.value = value;
    }

    /// Trata uma tecla (`mac` decide como Cmd/Ctrl viram `Keystroke`).
    pub fn handle_key(&mut self, ev: &KeyEvent, mac: bool) -> RecordOutcome {
        let plain = !ev.mods.ctrl && !ev.mods.alt && !ev.mods.meta && !ev.mods.shift;
        if plain && matches!(ev.key, Key::Backspace | Key::Delete) {
            self.recording = false;
            return if self.value.take().is_some() { RecordOutcome::Cleared } else { RecordOutcome::Ignored };
        }
        if !self.recording {
            if plain && matches!(ev.key, Key::Enter | Key::Space) {
                self.recording = true;
                return RecordOutcome::Started;
            }
            return RecordOutcome::Ignored;
        }
        if plain && ev.key == Key::Escape {
            self.recording = false;
            return RecordOutcome::Cancelled;
        }
        if is_modifier_key(ev.key) {
            return RecordOutcome::Ignored;
        }
        let ks = Keystroke::from_event_for(ev, mac);
        // F1..F24 não digitam nada: servem de atalho sozinhas (ou só com Shift).
        if !ks.has_modifier() && !matches!(ks.key, Key::F(_)) {
            return RecordOutcome::Ignored;
        }
        self.recording = false;
        RecordOutcome::Recorded(ks)
    }
}

/// Tecla que é só um modificador (Shift/Ctrl/Alt/Win, esquerdo ou direito): não fecha um atalho.
pub fn is_modifier_key(k: Key) -> bool {
    matches!(k, Key::Other(0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5) | Key::CapsLock)
}

/// Índice de `ks` em `taken` (atalhos já em uso), se houver.
pub fn find_conflict(taken: &[Keystroke], ks: &Keystroke) -> Option<usize> {
    taken.iter().position(|t| t == ks)
}
