//! Eventos de janela tipados, traduzidos de `hg_event`.
use crate::geometry::{point, size, Point, Size};
use higanbana_gpui_sys as sys;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    /// Lateral de trás (XBUTTON1).
    Back,
    /// Lateral da frente (XBUTTON2).
    Forward,
}

/// Sentido dos botões laterais do mouse (`Element::on_navigate`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavDirection {
    Back,
    Forward,
}

/// Modificadores ativos no momento do evento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    /// Control. **Transição:** no macOS também vem `true` com Cmd (significado obsoleto, para não
    /// quebrar `ev.ctrl('c')`); para atalhos de plataforma use [`Modifiers::command`].
    pub ctrl: bool,
    pub alt: bool,
    /// Cmd no macOS, tecla Windows no Win32.
    pub meta: bool,
    /// Caps Lock ligado (estado travado, não a tecla segurada).
    pub caps_lock: bool,
}

/// Evento de janela. Posições em pixels lógicos.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Close,
    /// Tamanho lógico novo e escala de DPI.
    Resize { size: Size, scale: f32 },
    MouseMove { position: Point, mods: Modifiers },
    MouseDown { position: Point, button: MouseButton, mods: Modifiers },
    MouseUp { position: Point, button: MouseButton, mods: Modifiers },
    /// Delta em "entalhes" da roda (1.0 = um clique).
    Scroll { delta: Point, mods: Modifiers },
    /// Maximizada/minimizada/fullscreen/foco mudou.
    WindowState(super::decor::WindowState),
    /// Outra thread chamou `Waker::wake`.
    Wake,
    /// Tema do sistema ou "reduzir movimento" mudou (valores novos; ver `gfx::system_dark`).
    Appearance { dark: bool, reduce_motion: bool },
    /// `key` é o virtual key do Windows.
    KeyDown { key: u32, repeat: bool, mods: Modifiers },
    KeyUp { key: u32, mods: Modifiers },
    Char(char),
    /// Arquivos do SO arrastados sobre a janela (repete enquanto o ponteiro anda).
    FileHover { paths: Vec<PathBuf>, position: Point },
    /// Arquivos do SO soltos na janela.
    FileDrop { paths: Vec<PathBuf>, position: Point },
    /// O arrasto de arquivos saiu da janela ou foi cancelado.
    FileLeave,
}

impl Modifiers {
    pub(crate) fn from_raw(m: u32) -> Self {
        Self {
            shift: m & sys::HG_MOD_SHIFT != 0,
            ctrl: m & sys::HG_MOD_CTRL != 0,
            alt: m & sys::HG_MOD_ALT != 0,
            meta: m & sys::HG_MOD_META != 0,
            caps_lock: m & sys::HG_MOD_CAPS != 0,
        }
    }

    /// Modificador de atalho da plataforma (copiar, colar, desfazer...): Cmd no macOS, Ctrl no resto.
    #[inline]
    pub fn command(&self) -> bool {
        if cfg!(target_os = "macos") { self.meta } else { self.ctrl }
    }

    /// O que o SO entrega com a tecla de comando apertada (útil em testes): no macOS
    /// `meta` + `ctrl` (transição), no resto só `ctrl`.
    pub fn platform_command() -> Self {
        Self { ctrl: true, meta: cfg!(target_os = "macos"), ..Self::default() }
    }
}

/// Caps Lock ligado agora: estado inicial, antes de chegar qualquer evento de tecla.
pub fn caps_lock() -> bool {
    unsafe { sys::hg_keyboard_caps_lock() != 0 }
}

fn button(b: u32) -> MouseButton {
    match b {
        1 => MouseButton::Right,
        2 => MouseButton::Middle,
        3 => MouseButton::Back,
        4 => MouseButton::Forward,
        _ => MouseButton::Left,
    }
}

impl Event {
    /// Como `from_raw`, lendo os caminhos de FILE_HOVER/FILE_DROP da janela `win`.
    pub(crate) fn from_raw_in(ev: &sys::hg_event, win: *const sys::hg_window) -> Option<Event> {
        let mut e = Self::from_raw(ev)?;
        if let Event::FileHover { paths, .. } | Event::FileDrop { paths, .. } = &mut e {
            *paths = dropped_paths(win, unsafe { ev.u.drop.count });
        }
        Some(e)
    }

    /// O core já entrega o mouse em pixels lógicos; o resize vem em físicos. Os caminhos
    /// de arquivo saem vazios aqui (ver `from_raw_in`).
    pub(crate) fn from_raw(ev: &sys::hg_event) -> Option<Event> {
        let mods = Modifiers::from_raw(ev.mods);
        let u = &ev.u;
        Some(unsafe {
            match ev.kind {
                sys::hg_event_kind_HG_EVENT_CLOSE => Event::Close,
                sys::hg_event_kind_HG_EVENT_RESIZE => {
                    let s = if u.resize.dpi_scale > 0.0 { u.resize.dpi_scale } else { 1.0 };
                    Event::Resize { size: size(u.resize.width as f32 / s, u.resize.height as f32 / s), scale: s }
                }
                sys::hg_event_kind_HG_EVENT_MOUSE_MOVE => {
                    Event::MouseMove { position: point(u.mouse.x, u.mouse.y), mods }
                }
                sys::hg_event_kind_HG_EVENT_MOUSE_DOWN => {
                    Event::MouseDown { position: point(u.mouse.x, u.mouse.y), button: button(u.mouse.button), mods }
                }
                sys::hg_event_kind_HG_EVENT_MOUSE_UP => {
                    Event::MouseUp { position: point(u.mouse.x, u.mouse.y), button: button(u.mouse.button), mods }
                }
                sys::hg_event_kind_HG_EVENT_SCROLL => Event::Scroll { delta: point(u.scroll.dx, u.scroll.dy), mods },
                sys::hg_event_kind_HG_EVENT_KEY_DOWN => {
                    Event::KeyDown { key: u.key.key, repeat: u.key.repeat != 0, mods }
                }
                sys::hg_event_kind_HG_EVENT_KEY_UP => Event::KeyUp { key: u.key.key, mods },
                sys::hg_event_kind_HG_EVENT_WAKE => Event::Wake,
                sys::hg_event_kind_HG_EVENT_APPEARANCE => Event::Appearance {
                    dark: u.appearance.dark != 0,
                    reduce_motion: u.appearance.reduce_motion != 0,
                },
                sys::hg_event_kind_HG_EVENT_WINDOW_STATE => Event::WindowState(super::decor::WindowState::from_flags(u.state.flags)),
                sys::hg_event_kind_HG_EVENT_CHAR => Event::Char(char::from_u32(u.text.codepoint)?),
                sys::hg_event_kind_HG_EVENT_FILE_HOVER => {
                    Event::FileHover { paths: Vec::new(), position: point(u.drop.x, u.drop.y) }
                }
                sys::hg_event_kind_HG_EVENT_FILE_DROP => {
                    Event::FileDrop { paths: Vec::new(), position: point(u.drop.x, u.drop.y) }
                }
                sys::hg_event_kind_HG_EVENT_FILE_LEAVE => Event::FileLeave,
                _ => return None,
            }
        })
    }
}

/// Caminhos do último arrasto de arquivos da janela (UTF-8 do core; no Windows o core já
/// converteu de UTF-16, no macOS vem do `NSURL.path`).
fn dropped_paths(win: *const sys::hg_window, count: u32) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        let mut len = 0usize;
        if unsafe { sys::hg_window_dropped_path(win, i, std::ptr::null_mut(), 0, &mut len) } != 0 {
            continue;
        }
        let mut buf = vec![0u8; len];
        if unsafe { sys::hg_window_dropped_path(win, i, buf.as_mut_ptr().cast(), buf.len(), &mut len) } != 0 {
            continue;
        }
        out.push(path_from_utf8(buf));
    }
    out
}

fn path_from_utf8(buf: Vec<u8>) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        PathBuf::from(std::ffi::OsString::from_vec(buf))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(&buf).into_owned())
    }
}

#[cfg(test)]
mod mod_tests {
    use super::*;

    #[test]
    fn appearance_vem_do_evento_cru() {
        let mut ev: sys::hg_event = unsafe { std::mem::zeroed() };
        ev.kind = sys::hg_event_kind_HG_EVENT_APPEARANCE;
        ev.u.appearance.dark = 1;
        assert_eq!(Event::from_raw(&ev), Some(Event::Appearance { dark: true, reduce_motion: false }));
        ev.u.appearance.dark = 0;
        ev.u.appearance.reduce_motion = 1;
        assert_eq!(Event::from_raw(&ev), Some(Event::Appearance { dark: false, reduce_motion: true }));
    }

    #[test]
    fn arquivos_vem_do_evento_cru_sem_caminhos() {
        let mut ev: sys::hg_event = unsafe { std::mem::zeroed() };
        ev.kind = sys::hg_event_kind_HG_EVENT_FILE_DROP;
        ev.u.drop.x = 3.0;
        ev.u.drop.y = 4.0;
        assert_eq!(Event::from_raw(&ev), Some(Event::FileDrop { paths: vec![], position: point(3.0, 4.0) }));
        ev.kind = sys::hg_event_kind_HG_EVENT_FILE_HOVER;
        assert_eq!(Event::from_raw(&ev), Some(Event::FileHover { paths: vec![], position: point(3.0, 4.0) }));
        ev.kind = sys::hg_event_kind_HG_EVENT_FILE_LEAVE;
        assert_eq!(Event::from_raw(&ev), Some(Event::FileLeave));
    }

    #[test]
    fn modifiers_from_raw_flags() {
        assert_eq!(Modifiers::from_raw(0), Modifiers::default());
        let all = Modifiers::from_raw(sys::HG_MOD_SHIFT | sys::HG_MOD_CTRL | sys::HG_MOD_ALT | sys::HG_MOD_META | sys::HG_MOD_CAPS);
        assert_eq!(all, Modifiers { shift: true, ctrl: true, alt: true, meta: true, caps_lock: true });
        let m = Modifiers::from_raw(sys::HG_MOD_META);
        assert!(m.meta && !m.ctrl && !m.caps_lock);
        assert!(Modifiers::from_raw(sys::HG_MOD_CAPS).caps_lock);
        assert_eq!(m.command(), cfg!(target_os = "macos"));
        assert_eq!(Modifiers::from_raw(sys::HG_MOD_CTRL).command(), !cfg!(target_os = "macos"));
    }
}
