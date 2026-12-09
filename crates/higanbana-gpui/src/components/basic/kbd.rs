//! Kbd (kit): atalho de teclado como "Ctrl+K", fundo muted e texto xs.
use super::Component;
use crate::cx::RenderCx;
use crate::element::{div, text, Element};
use crate::style::Styled;

/// `Kbd::new("ctrl-k")`: teclas separadas por `-`, modificadores antes.
/// `Kbd::keystroke(&ks)`: o mesmo texto de `Keystroke::display` (`⌘⇧K` × `Ctrl+Shift+K`).
pub struct Kbd {
    stroke: String,
    /// Texto pronto (`keystroke`); `None` = deriva de `stroke` com `label`.
    pub(crate) label: Option<String>,
    outline: bool,
}

impl Kbd {
    pub fn new(stroke: impl Into<String>) -> Self {
        Kbd { stroke: stroke.into(), label: None, outline: false }
    }

    /// A partir de um `Keystroke` já validado (o mesmo usado em `App::bind`).
    pub fn keystroke(ks: &crate::input::Keystroke) -> Self {
        Kbd { stroke: String::new(), label: Some(ks.display()), outline: false }
    }

    /// Com borda e fundo do tema (variante `outline` do kit).
    pub fn outline(mut self) -> Self {
        self.outline = true;
        self
    }

    /// Texto exibido, como o kit. Windows/Linux: `ctrl-k` → `Ctrl+K`. macOS: `ctrl-k` → `⌘K`
    /// (o core entrega Command como `ctrl`, então o atalho que o app escuta é o do Command).
    pub fn label(stroke: &str) -> String {
        label_for(stroke, cfg!(target_os = "macos"))
    }
}

/// `mac`: símbolos do macOS na ordem do sistema (⌃⌥⇧⌘), sem separador.
pub(crate) fn label_for(stroke: &str, mac: bool) -> String {
    let (mut ctrl, mut alt, mut shift, mut cmd) = (false, false, false, false);
    let mut key = String::new();
    for part in stroke.split('-').filter(|p| !p.is_empty()) {
        match part {
            "ctrl" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "cmd" | "win" | "super" => cmd = true,
            k => key = key_name(k),
        }
    }
    if mac {
        // `ctrl` e `cmd` chegam iguais ao app no macOS: os dois aparecem como ⌘.
        let mods = [(alt, "⌥"), (shift, "⇧"), (ctrl || cmd, "⌘")];
        let mut s: String = mods.iter().filter(|(on, _)| *on).map(|(_, m)| *m).collect();
        s.push_str(&key);
        return s;
    }
    let mods = [(ctrl, "Ctrl"), (alt, "Alt"), (shift, "Shift"), (cmd, "Win")];
    let mut parts: Vec<String> = mods.iter().filter(|(on, _)| *on).map(|(_, m)| (*m).to_owned()).collect();
    parts.push(key);
    parts.join("+")
}

fn key_name(k: &str) -> String {
    match k {
        "pageup" => "Page Up".into(),
        "pagedown" => "Page Down".into(),
        "escape" => "Esc".into(),
        _ if k.chars().count() == 1 => k.to_uppercase(),
        _ => {
            let mut c = k.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    }
}

impl<V> Component<V> for Kbd {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let e = div()
            .flex_shrink_0()
            .justify_center()
            .px(4.0)
            .py(2.0)
            .min_w(20.0)
            .rounded(t.radius / 2.0)
            .text_color(t.muted_foreground)
            .text_size(t.typography.xs)
            .whitespace_nowrap()
            .child(text(self.label.unwrap_or_else(|| Self::label(&self.stroke))));
        if self.outline {
            e.border(1.0, t.border).bg(t.background)
        } else {
            e.bg(t.muted)
        }
    }
}
