//! Tradução de eventos de janela em handlers, mudanças de estado e sujeira.
use super::report::FrameWork as Dirty;
use super::run::Runner;
use super::View;
use crate::cx::EventCx;
use crate::gfx::Event;
use crate::input::{Key, KeyEvent};

impl<V: View> Runner<'_, V> {
    /// Processa um evento. `false` = encerrar o app.
    pub(super) fn handle(&mut self, ev: Event) -> bool {
        let focus_before = self.tree.focus_info();
        let mut cx = EventCx::default();
        match ev {
            Event::Close => super::close_requested(&mut self.view, &mut cx),
            Event::Resize { size, scale } => {
                if scale != self.scale {
                    self.scale = scale;
                    self.text_scale.set(scale);
                    self.tree.clear_measure_cache();
                }
                self.viewport = size;
                self.win.invalidate();
                self.mark(Dirty::Relayout);
            }
            Event::MouseMove { position, mods } => {
                if self.tree.pointer_move(position, mods, &mut self.view, &mut cx) {
                    let d = if self.tree.take_scroll_rerender() { Dirty::Rebuild } else { Dirty::Repaint };
                    self.mark(d);
                }
            }
            Event::MouseDown { position, button, mods } => {
                if self.tree.mouse_down(position, button, mods, &mut self.view, &mut cx) {
                    let d = if self.tree.take_scroll_rerender() { Dirty::Rebuild } else { Dirty::Repaint };
                    self.mark(d);
                }
            }
            Event::MouseUp { position, button, mods } => {
                self.tree.mouse_up(position, button, mods, &mut self.view, &mut cx);
            }
            Event::Scroll { delta, mods } => {
                if self.tree.wheel(delta.x, delta.y, mods, &mut self.view, &mut cx) {
                    let d = if self.tree.take_scroll_rerender() { Dirty::Rebuild } else { Dirty::Repaint };
                    self.mark(d);
                }
            }
            Event::KeyDown { key, repeat, mods } => {
                let ev = KeyEvent { key: Key::from_vk(key), mods, repeat };
                self.tree.key_down(&ev, &mut self.view, &mut cx);
            }
            Event::Char(c) => {
                self.tree.char_input(c, &mut self.view, &mut cx);
            }
            Event::KeyUp { .. } => {}
            Event::FileHover { ref paths, position } => {
                if self.tree.file_hover(position, paths.clone()) {
                    self.mark(Dirty::Rebuild);
                }
            }
            Event::FileLeave => {
                if self.tree.file_leave() {
                    self.mark(Dirty::Rebuild);
                }
            }
            Event::FileDrop { ref paths, position } => {
                self.tree.file_drop(position, paths.clone(), &mut self.view, &mut cx);
                self.mark(Dirty::Rebuild);
            }
            Event::Wake => {
                // Mensagens e tarefas prontas são entregues em `tick`; elas pedem o que precisam.
                if self.win.take_wake() {
                    self.mark(Dirty::Rebuild);
                }
            }
            Event::Appearance { dark, reduce_motion } => self.appearance(dark, reduce_motion),
            Event::WindowState(s) => {
                if s != self.window_state {
                    // Minimizar, restaurar, tela cheia: não conta com o que estava na tela.
                    self.win.invalidate();
                    self.window_state = s;
                    self.mark(Dirty::Rebuild);
                }
            }
        }
        if matches!(ev, Event::MouseMove { .. } | Event::MouseDown { .. } | Event::MouseUp { .. }) {
            self.win.set_cursor(self.tree.cursor());
        }
        let alive = self.apply(cx);
        if self.tree.focus_info() != focus_before {
            self.mark(Dirty::Rebuild);
        }
        alive
    }

    /// Tema/movimento do sistema mudou: segue o que o app não fixou e reconstrói
    /// (quem lê `cx.system_dark()` vê o valor novo).
    pub(super) fn appearance(&mut self, dark: bool, reduce_motion: bool) {
        if self.motion_follows_system {
            self.animator.set_reduce_motion(reduce_motion);
            self.tree.set_reduce_motion(reduce_motion);
        }
        if dark != self.system_dark {
            self.system_dark = dark;
            if let Some((light, dark_theme)) = &self.system_theme {
                let to = if dark { dark_theme.clone() } else { light.clone() };
                self.start_theme_fade(to);
            }
        }
        self.mark(Dirty::Rebuild);
    }
}
