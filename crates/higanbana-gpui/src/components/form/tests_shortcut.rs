//! ShortcutRecorder: estado puro (gravar, limpar, cancelar) e conflitos.
use super::shortcut_state::*;
use crate::gfx::Modifiers;
use crate::input::{Key, KeyEvent, Keystroke};

fn ev(key: Key, ctrl: bool, shift: bool) -> KeyEvent {
    KeyEvent::new(key, Modifiers { ctrl, shift, ..Modifiers::default() })
}

fn recording() -> ShortcutRecorderState {
    let mut s = ShortcutRecorderState::default();
    s.start();
    s
}

#[test]
fn grava_tecla_com_modificador() {
    let mut s = recording();
    let out = s.handle_key(&ev(Key::Char('k'), true, true), false);
    let ks = Keystroke::parse_for("ctrl-shift-k", false).unwrap();
    assert_eq!(out, RecordOutcome::Recorded(ks));
    assert!(!s.recording);
}

#[test]
fn ignora_sem_modificador_e_so_modificador() {
    let mut s = recording();
    assert_eq!(s.handle_key(&ev(Key::Char('k'), false, false), false), RecordOutcome::Ignored);
    assert_eq!(s.handle_key(&ev(Key::Char('k'), false, true), false), RecordOutcome::Ignored);
    assert_eq!(s.handle_key(&ev(Key::Other(0x11), true, false), false), RecordOutcome::Ignored);
    assert!(s.recording);
}

#[test]
fn backspace_limpa_e_escape_cancela() {
    let ks = Keystroke::parse_for("ctrl-k", false).unwrap();
    let mut s = ShortcutRecorderState::new(Some(ks));
    s.start();
    assert_eq!(s.handle_key(&ev(Key::Escape, false, false), false), RecordOutcome::Cancelled);
    assert_eq!(s.value, Some(ks));
    assert!(!s.recording);
    assert_eq!(s.handle_key(&ev(Key::Backspace, false, false), false), RecordOutcome::Cleared);
    assert_eq!(s.value, None);
    assert_eq!(s.handle_key(&ev(Key::Backspace, false, false), false), RecordOutcome::Ignored);
}

#[test]
fn enter_comeca_a_gravar() {
    let mut s = ShortcutRecorderState::default();
    assert_eq!(s.handle_key(&ev(Key::Enter, false, false), false), RecordOutcome::Started);
    assert!(s.recording);
}

#[test]
fn conflito_acha_o_indice() {
    let a = Keystroke::parse_for("ctrl-k", false).unwrap();
    let b = Keystroke::parse_for("ctrl-p", false).unwrap();
    assert_eq!(find_conflict(&[a, b], &b), Some(1));
    assert_eq!(find_conflict(&[a], &b), None);
}
