//! Combinação de teclas textual (`"cmd-shift-k"`): parser, comparação com `KeyEvent` e
//! formatação (`⌘⇧K` no macOS, `Ctrl+Shift+K` no resto).
use super::key::{Key, KeyEvent};
use crate::gfx::Modifiers;
use std::fmt;

/// Teclas de pontuação: caractere ↔ virtual key OEM do Windows (o core entrega `Key::Other(vk)`).
const PUNCT: [(char, u32); 11] = [
    (';', 0xBA),
    ('=', 0xBB),
    (',', 0xBC),
    ('-', 0xBD),
    ('.', 0xBE),
    ('/', 0xBF),
    ('`', 0xC0),
    ('[', 0xDB),
    ('\\', 0xDC),
    (']', 0xDD),
    ('\'', 0xDE),
];

/// Combinação de teclas. Os modificadores já estão resolvidos para a plataforma: `cmd` vira
/// `meta` no macOS e `ctrl` no resto; `meta`/`super`/`win` é sempre `meta`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Keystroke {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

/// Texto que não é uma combinação válida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeystrokeError {
    Empty,
    /// Só modificadores, sem tecla (`"ctrl-shift"`).
    MissingKey,
    /// Duas teclas não modificadoras (`"a-b"`).
    MultipleKeys,
    UnknownToken(String),
}

impl fmt::Display for KeystrokeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "atalho vazio"),
            Self::MissingKey => write!(f, "atalho sem tecla"),
            Self::MultipleKeys => write!(f, "atalho com mais de uma tecla"),
            Self::UnknownToken(t) => write!(f, "tecla desconhecida: {t:?}"),
        }
    }
}

impl std::error::Error for KeystrokeError {}

impl Keystroke {
    /// `"cmd-shift-k"`, `"ctrl-alt-delete"`, `"f5"`, `"cmd-/"`, `"ctrl--"`. Sem diferença de
    /// maiúsculas. Modificadores: `cmd`/`command` (Cmd no macOS, Ctrl no resto), `ctrl`/`control`,
    /// `alt`/`option`, `shift`, `meta`/`super`/`win`.
    pub fn parse(s: &str) -> Result<Self, KeystrokeError> {
        Self::parse_for(s, cfg!(target_os = "macos"))
    }

    /// `parse` para uma plataforma escolhida (`mac`), para testes.
    pub fn parse_for(s: &str, mac: bool) -> Result<Self, KeystrokeError> {
        let s = s.trim().to_ascii_lowercase();
        if s.is_empty() {
            return Err(KeystrokeError::Empty);
        }
        // `-` como tecla: `"-"` ou terminando em `"--"`.
        let (mods, tail) = if s == "-" {
            ("", Some("-"))
        } else if let Some(m) = s.strip_suffix("--") {
            (m, Some("-"))
        } else {
            (s.as_str(), None)
        };
        let mut ks = Keystroke { key: Key::Other(0), ctrl: false, alt: false, shift: false, meta: false };
        let mut key = tail.map(parse_key).transpose()?;
        for tok in mods.split('-').filter(|_| !mods.is_empty()) {
            if tok.is_empty() {
                return Err(KeystrokeError::UnknownToken(s.clone()));
            }
            match tok {
                "cmd" | "command" if mac => ks.meta = true,
                "cmd" | "command" => ks.ctrl = true,
                "ctrl" | "control" => ks.ctrl = true,
                "alt" | "option" | "opt" => ks.alt = true,
                "shift" => ks.shift = true,
                "meta" | "super" | "win" => ks.meta = true,
                t if key.is_some() => {
                    parse_key(t)?;
                    return Err(KeystrokeError::MultipleKeys);
                }
                t => key = Some(parse_key(t)?),
            }
        }
        ks.key = key.ok_or(KeystrokeError::MissingKey)?;
        Ok(ks)
    }

    /// Tem ctrl, alt ou meta (shift sozinho não conta): despacha antes dos handlers.
    pub fn has_modifier(&self) -> bool {
        self.ctrl || self.alt || self.meta
    }

    /// Mesma tecla e exatamente os mesmos modificadores (Caps Lock ignorado).
    ///
    /// No macOS o core ainda entrega Cmd como `ctrl + meta` (transição); aqui `ctrl` só conta
    /// quando `meta` está solto. Assim `"cmd-x"` casa com Cmd+X e `"ctrl-x"` só com o Control
    /// físico. Efeito colateral: Ctrl+Cmd físicos juntos parecem só Cmd.
    pub fn matches(&self, ev: &KeyEvent) -> bool {
        self.matches_for(ev, cfg!(target_os = "macos"))
    }

    /// `matches` para uma plataforma escolhida (`mac`), para testes.
    pub fn matches_for(&self, ev: &KeyEvent, mac: bool) -> bool {
        *self == Self::from_mods(ev.key, ev.mods, mac)
    }

    /// Keystroke equivalente a um evento (modificadores normalizados como em `matches`).
    pub fn from_event(ev: &KeyEvent) -> Self {
        Self::from_mods(ev.key, ev.mods, cfg!(target_os = "macos"))
    }

    /// `from_event` para uma plataforma escolhida (`mac`), para testes.
    pub fn from_event_for(ev: &KeyEvent, mac: bool) -> Self {
        Self::from_mods(ev.key, ev.mods, mac)
    }

    fn from_mods(key: Key, m: Modifiers, mac: bool) -> Self {
        let ctrl = if mac { m.ctrl && !m.meta } else { m.ctrl };
        Keystroke { key, ctrl, alt: m.alt, shift: m.shift, meta: m.meta }
    }

    /// Texto para o usuário: `⌘⇧K` no macOS, `Ctrl+Shift+K` no resto.
    pub fn display(&self) -> String {
        self.display_for(cfg!(target_os = "macos"))
    }

    /// `display` para uma plataforma escolhida (`mac`).
    pub fn display_for(&self, mac: bool) -> String {
        let key = key_label(self.key, mac);
        if mac {
            // Ordem do sistema: ⌃⌥⇧⌘.
            let mods = [(self.ctrl, "⌃"), (self.alt, "⌥"), (self.shift, "⇧"), (self.meta, "⌘")];
            let mut s: String = mods.iter().filter(|(on, _)| *on).map(|(_, m)| *m).collect();
            s.push_str(&key);
            return s;
        }
        let mods = [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.meta, "Win")];
        let mut parts: Vec<String> = mods.iter().filter(|(on, _)| *on).map(|(_, m)| (*m).to_owned()).collect();
        parts.push(key);
        parts.join("+")
    }
}

impl std::str::FromStr for Keystroke {
    type Err = KeystrokeError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

fn parse_key(t: &str) -> Result<Key, KeystrokeError> {
    let k = match t {
        "enter" | "return" => Key::Enter,
        "escape" | "esc" => Key::Escape,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "insert" | "ins" => Key::Insert,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        _ => {
            let mut cs = t.chars();
            match (cs.next(), cs.next()) {
                (Some(c), None) if c.is_ascii_alphanumeric() => Key::Char(c),
                (Some(c), None) => match PUNCT.iter().find(|(p, _)| *p == c) {
                    Some(&(_, vk)) => Key::Other(vk),
                    None => return Err(KeystrokeError::UnknownToken(t.into())),
                },
                _ => match t.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                    Some(n @ 1..=24) => Key::F(n),
                    _ => return Err(KeystrokeError::UnknownToken(t.into())),
                },
            }
        }
    };
    Ok(k)
}

fn key_label(k: Key, mac: bool) -> String {
    let s = match k {
        Key::Char(c) => return c.to_ascii_uppercase().to_string(),
        Key::F(n) => return format!("F{n}"),
        Key::Other(vk) => return PUNCT.iter().find(|(_, v)| *v == vk).map_or_else(|| format!("#{vk:X}"), |(c, _)| c.to_string()),
        Key::Enter if mac => "↩",
        Key::Escape if mac => "⎋",
        Key::Tab if mac => "⇥",
        Key::Backspace if mac => "⌫",
        Key::Delete if mac => "⌦",
        Key::Up if mac => "↑",
        Key::Down if mac => "↓",
        Key::Left if mac => "←",
        Key::Right if mac => "→",
        Key::Enter => "Enter",
        Key::Escape => "Esc",
        Key::Tab => "Tab",
        Key::Backspace => "Backspace",
        Key::Delete => "Delete",
        Key::Up => "Up",
        Key::Down => "Down",
        Key::Left => "Left",
        Key::Right => "Right",
        Key::Space => "Space",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "Page Up",
        Key::PageDown => "Page Down",
        Key::Insert => "Insert",
        Key::CapsLock => "Caps Lock",
    };
    s.to_owned()
}
