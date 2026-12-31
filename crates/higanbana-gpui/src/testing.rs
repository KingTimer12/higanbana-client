//! App sem janela para testes: o mesmo ciclo do `App::run` (render, layout, o que o render adiou,
//! timers, tarefas, foco, rolagem), com o relógio na mão do teste.
//!
//! ```
//! use higanbana_gpui::{prelude::*, testing::Headless};
//! use std::time::Duration;
//!
//! struct Clock { ticks: u32 }
//! impl View for Clock {
//!     fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self> {
//!         if self.ticks == 0 {
//!             cx.defer(|_, cx| {
//!                 cx.spawn_timer(Duration::from_secs(2), |v: &mut Self, cx| { v.ticks += 1; cx.notify(); });
//!             });
//!         }
//!         text(self.ticks.to_string())
//!     }
//! }
//!
//! let mut view = Clock { ticks: 0 };
//! let mut app = Headless::new(800.0, 600.0);
//! app.settle(&mut view);
//! app.advance(&mut view, Duration::from_secs(2));
//! assert_eq!(view.ticks, 1);
//! ```
//!
//! Não pinta nem fala com o sistema: a área de transferência fica na memória, e os pedidos à
//! janela só são guardados (`take_window_commands`, `title`).
use crate::anim::Animator;
use crate::app::{run_after_layout, View};
use crate::cx::services::{install, Services};
use crate::cx::{EventCx, RenderCx, ScrollRequest, Tasks, Timers};
use crate::element::{Element, ElementId};
use crate::geometry::{point, Size};
use crate::gfx::{BackendKind, FontSpec, Modifiers, MouseButton, Stats, Waker, WindowCommand};
use crate::input::{Key, KeyEvent, Keystroke};
use crate::layout::TextMeasurer;
use crate::style::TextStyle;
use crate::text_input::Clipboard;
use crate::theme::Theme;
use crate::tree::Tree;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Passo de uma animação em curso no relógio do teste.
const FRAME: Duration = Duration::from_millis(16);
/// Quadros seguidos sem o relógio andar antes de `settle` acusar um app que nunca dorme.
const MAX_FRAMES: usize = 100;

/// Medidor de texto de largura fixa: cada caractere tem 0,6 do tamanho da fonte e cada linha, 1,4.
#[derive(Clone, Copy, Debug, Default)]
pub struct Monospace;

impl TextMeasurer for Monospace {
    fn measure(&mut self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Size {
        let (cw, line) = (style.size * 0.6, style.size * 1.4);
        let widest = text.split('\n').map(|l| l.chars().count()).max().unwrap_or(0) as f32 * cw;
        match max_width {
            Some(max) if style.wrap && max > 0.0 && widest > max => {
                let per_line = (max / cw).floor().max(1.0);
                let lines: f32 = text.split('\n').map(|l| (l.chars().count() as f32 / per_line).ceil().max(1.0)).sum();
                Size { width: max, height: lines * line }
            }
            _ => Size { width: widest, height: text.split('\n').count() as f32 * line },
        }
    }
}

#[derive(Default)]
struct MemClipboard(Option<String>);

impl Clipboard for MemClipboard {
    fn set_text(&mut self, text: &str) {
        self.0 = Some(text.to_owned());
    }

    fn get_text(&mut self) -> Option<String> {
        self.0.clone()
    }
}

type RenderFn<V> = Box<dyn Fn(&mut V, &mut RenderCx<'_, V>) -> Element<V>>;

/// Um app sem janela. A view fica com o teste, que a passa a cada chamada; fora `frame`, toda
/// chamada termina com a tela em dia (`settle`).
pub struct Headless<V> {
    /// A árvore do último quadro (`rect`, `find`, `scroll_offset`...).
    pub tree: Tree<V>,
    theme: Theme,
    /// Muda a cada troca de tema (invalida `cx.memo`).
    theme_rev: u64,
    render: RenderFn<V>,
    services: Rc<Services>,
    viewport: Size,
    animator: Animator,
    timers: Timers,
    tasks: Tasks,
    scrolls: Vec<ScrollRequest>,
    drag_repeat: crate::input::DragRepeat,
    captures: crate::app::Captures,
    now: Instant,
    /// Quando o app pediu para ser reconstruído sem evento.
    wake: Option<Instant>,
    dirty: bool,
    title: Option<String>,
    commands: Vec<WindowCommand>,
    quit: bool,
}

impl<V: View> Headless<V> {
    /// Janela de `width` x `height` px lógicos com o render da própria view.
    pub fn new(width: f32, height: f32) -> Self {
        Self::with_render(width, height, |v: &mut V, cx| v.render(cx))
    }
}

impl<V: 'static> Headless<V> {
    /// Só um pedaço da tela (um componente), sem precisar de uma `View`.
    pub fn with_render(width: f32, height: f32, render: impl Fn(&mut V, &mut RenderCx<'_, V>) -> Element<V> + 'static) -> Self {
        let theme = Theme::dark();
        Self {
            tree: Tree::new(),
            services: Rc::new(Services::new(Monospace, theme.typography.family).with_clipboard(MemClipboard::default())),
            theme,
            theme_rev: 0,
            render: Box::new(render),
            viewport: Size { width, height },
            animator: Animator::default(),
            timers: Timers::default(),
            tasks: Tasks::default(),
            scrolls: Vec::new(),
            drag_repeat: Default::default(),
            captures: Default::default(),
            now: Instant::now(),
            wake: None,
            dirty: true,
            title: None,
            commands: Vec::new(),
            quit: false,
        }
    }

    pub fn theme(mut self, theme: Theme) -> Self {
        self.set_theme(theme);
        self
    }

    /// Troca o medidor de texto (padrão: [`Monospace`]).
    pub fn measurer(self, m: impl TextMeasurer + 'static) -> Self {
        *self.services.measurer.borrow_mut() = Box::new(m);
        self
    }

    /// Animações vão direto ao fim.
    pub fn reduce_motion(mut self) -> Self {
        self.set_reduce_motion(true);
        self
    }

    fn set_reduce_motion(&mut self, on: bool) {
        self.animator.set_reduce_motion(on);
        self.tree.set_reduce_motion(on);
    }

    fn set_theme(&mut self, theme: Theme) {
        self.services.family.set(theme.typography.family);
        self.theme = theme;
        self.theme_rev += 1;
        self.dirty = true;
    }

    /// O relógio do teste (o `cx.now()` dos renders). Só `advance` o move.
    pub fn now(&self) -> Instant {
        self.now
    }

    /// Último título pedido com `cx.set_title`.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Pedidos à janela desde a última chamada. `cx.close()` aparece aqui como `Close`: quem
    /// quiser o veto chama `View::on_close`.
    pub fn take_window_commands(&mut self) -> Vec<WindowCommand> {
        std::mem::take(&mut self.commands)
    }

    /// O app pediu para encerrar (`cx.quit()`).
    pub fn has_quit(&self) -> bool {
        self.quit
    }

    /// Timers à espera.
    pub fn pending_timers(&self) -> usize {
        self.timers.len()
    }

    /// Tarefas (`spawn`, `responder`) sem resultado entregue.
    pub fn pending_tasks(&self) -> usize {
        self.tasks.len()
    }

    /// Um quadro: render, layout, rolagens pedidas e, por fim, `on_visible` e `cx.defer`.
    pub fn frame(&mut self, view: &mut V) {
        let _s = install(self.services.clone());
        self.dirty = false;
        self.wake = self.wake.filter(|w| *w > self.now);
        self.animator.begin();
        let mut cx = RenderCx::new(&self.theme, BackendKind::Auto, &[], Stats::default(), &mut self.animator).with_focus(self.tree.focus_info());
        cx.now = self.now;
        cx.theme_rev = self.theme_rev;
        cx.load_tree_state(&self.tree, self.viewport);
        let root = (self.render)(view, &mut cx);
        let (wake, focus, deferred) = (cx.wake, cx.focus_request, std::mem::take(&mut cx.deferred));
        self.scrolls.append(&mut cx.scroll_requests);
        for req in std::mem::take(&mut cx.tasks) {
            self.tasks.submit(req, &Waker::noop());
        }
        let t = &self.theme.typography;
        let base = TextStyle { font: FontSpec::new(t.family, 400, false), size: t.sm, color: self.theme.foreground, wrap: true, max_lines: None };
        self.tree.rebuild(root, &base, self.viewport, &mut **self.services.measurer.borrow_mut());
        self.tree.focus_from_render(focus);
        let anim = self.animator.next_frame().map(|d| self.now + d.max(FRAME));
        self.animator.end();
        for w in [wake, anim].into_iter().flatten() {
            self.wake_at(w);
        }
        for r in std::mem::take(&mut self.scrolls) {
            self.tree.apply_scroll(r);
        }
        // Como no app: hover com transição, entradas, laços e sinais andam depois do layout. Aqui
        // o quadro seguinte deles também passa pelo render.
        crate::live::take_pending();
        let step = self.tree.run_motion(self.now, &mut **self.services.measurer.borrow_mut());
        if let Some(d) = step.next {
            self.wake_at(self.now + d.max(FRAME));
        }
        self.dirty |= self.tree.take_scroll_rerender() | self.tree.take_focus_moved();
        if self.captures.due(true) {
            let cx = self.captures.deliver(view, &Err(crate::error::Error::invalid("o Headless não pinta")));
            self.apply(cx);
        }
        let visible = self.tree.take_visible();
        if let Some(cx) = run_after_layout(view, visible, deferred) {
            self.apply(cx);
        }
    }

    /// Quadros até nada mais mudar sem o relógio andar. Um app que se reconstrói sem parar (um
    /// `cx.notify()` a cada `defer`) entra em pânico aqui.
    pub fn settle(&mut self, view: &mut V) {
        for _ in 0..MAX_FRAMES {
            if !self.dirty && self.wake.is_none_or(|w| w > self.now) {
                return;
            }
            self.frame(view);
        }
        panic!("o app pediu {MAX_FRAMES} quadros seguidos sem o relógio andar: ele nunca dormiria");
    }

    /// Anda o relógio, rodando na ordem os timers, animações e reconstruções que vencem no caminho.
    pub fn advance(&mut self, view: &mut V, by: Duration) {
        let end = self.now + by;
        self.settle(view);
        self.drag_repeat.poll(&self.tree, self.now);
        while let Some(at) = [self.timers.next_deadline(), self.wake, self.drag_repeat.deadline()].into_iter().flatten().min().filter(|t| *t <= end) {
            self.now = self.now.max(at);
            let _s = install(self.services.clone());
            if let Some(cx) = self.timers.fire_due(self.now, view) {
                self.apply(cx);
            }
            if let Some(p) = self.drag_repeat.poll(&self.tree, self.now) {
                self.dispatch(view, |t, v, cx| t.pointer_move(p, Modifiers::default(), v, cx));
            }
            self.settle(view);
        }
        self.now = end;
    }

    /// Espera as tarefas em segundo plano e entrega os resultados à view, incluindo os das que
    /// elas criarem. Espera de verdade, até `timeout`: `false` = ainda há tarefa sem resposta
    /// (um `Responder` que ninguém respondeu, por exemplo).
    pub fn wait_tasks(&mut self, view: &mut V, timeout: Duration) -> bool {
        let start = Instant::now();
        self.settle(view);
        while !self.tasks.is_empty() {
            let left = timeout.saturating_sub(start.elapsed());
            let _s = install(self.services.clone());
            if let Some(cx) = self.tasks.drain_blocking(view, left) {
                self.apply(cx);
                self.settle(view);
            } else if start.elapsed() >= timeout {
                return false;
            }
        }
        true
    }

    /// Roda `f` como um handler e aplica o que ele pediu.
    pub fn update<R>(&mut self, view: &mut V, f: impl FnOnce(&mut V, &mut EventCx) -> R) -> R {
        self.dispatch(view, |_, v, cx| f(v, cx))
    }

    /// Como `update`, com a árvore: para os eventos sem atalho aqui (`tree.wheel`,
    /// `tree.pointer_move`, `tree.file_drop`...).
    pub fn dispatch<R>(&mut self, view: &mut V, f: impl FnOnce(&mut Tree<V>, &mut V, &mut EventCx) -> R) -> R {
        self.settle(view);
        let _s = install(self.services.clone());
        let focus = self.tree.focus_info();
        let mut cx = EventCx::default();
        let r = f(&mut self.tree, view, &mut cx);
        self.apply(cx);
        self.dirty |= self.tree.focus_info() != focus;
        self.dirty |= self.tree.take_scroll_rerender();
        self.settle(view);
        r
    }

    /// Clique com o botão esquerdo no meio do elemento `id`. Entra em pânico se ele não está na tela.
    pub fn click(&mut self, view: &mut V, id: impl Into<ElementId>) {
        self.settle(view);
        let i = self.tree.find(id).expect("elemento clicado não está na tela");
        let r = self.tree.rect(i);
        let p = point(r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height / 2.0);
        let m = Modifiers::default();
        self.dispatch(view, |t, v, cx| t.pointer_move(p, m, v, cx));
        self.dispatch(view, |t, v, cx| t.mouse_down(p, MouseButton::Left, m, v, cx));
        self.dispatch(view, |t, v, cx| t.mouse_up(p, MouseButton::Left, m, v, cx));
    }

    /// Aperta uma combinação (`"enter"`, `"cmd-s"`; ver `Keystroke::parse`). Devolve se alguém
    /// tratou. Entra em pânico com texto inválido.
    pub fn press(&mut self, view: &mut V, keystroke: &str) -> bool {
        let k = crate::input::parse_or_panic(keystroke);
        let ev = key_event(k);
        self.dispatch(view, |t, v, cx| t.key_down(&ev, v, cx))
    }

    /// Digita `text` no elemento com foco, um caractere por vez.
    pub fn type_text(&mut self, view: &mut V, text: &str) {
        for c in text.chars() {
            if c == '\n' {
                self.dispatch(view, |t, v, cx| t.key_down(&KeyEvent::new(Key::Enter, Modifiers::default()), v, cx));
            } else {
                self.dispatch(view, |t, v, cx| t.char_input(c, v, cx));
            }
        }
    }

    fn wake_at(&mut self, at: Instant) {
        self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
    }

    /// O que `Runner::apply` faz, menos o que precisa da janela.
    fn apply(&mut self, mut cx: EventCx) {
        self.quit |= cx.quit;
        if let Some((t, _)) = cx.theme.take() {
            // Sem o cross-fade: o teste vê o tema final no próximo render.
            self.set_theme(t);
        }
        if let Some((light, dark)) = cx.system_theme.take() {
            // O teste não segue o sistema: `RenderCx::system_dark` é sempre falso aqui.
            let _ = dark;
            self.set_theme(light);
        }
        if let Some(on) = cx.reduce_motion {
            self.set_reduce_motion(on);
        }
        self.tree.keymap.apply(std::mem::take(&mut cx.keymap_ops));
        self.title = cx.title.take().or(self.title.take());
        self.commands.append(&mut cx.window_commands);
        if let Some(req) = cx.focus {
            let before = self.tree.focus_info();
            self.tree.apply_focus(req);
            self.dirty |= self.tree.focus_info() != before;
        }
        self.timers.absorb(&mut cx, self.now);
        self.tasks.absorb(&mut cx, &Waker::noop());
        self.dirty |= !cx.scroll_requests.is_empty() | cx.notified | crate::live::take_pending();
        self.scrolls.append(&mut cx.scroll_requests);
        self.dirty |= self.captures.absorb(&mut cx);
        if cx.animation_frame {
            self.wake_at(self.now + FRAME);
        }
    }
}

/// O evento que o sistema entregaria (no macOS, Cmd também liga `ctrl`; ver `Modifiers::ctrl`).
fn key_event(k: Keystroke) -> KeyEvent {
    let ctrl = k.ctrl || (cfg!(target_os = "macos") && k.meta);
    KeyEvent::new(k.key, Modifiers { shift: k.shift, ctrl, alt: k.alt, meta: k.meta, caps_lock: false })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::basic::{Button, Component};
    use crate::components::form::Input;
    use crate::element::div;
    use crate::style::Styled;
    use crate::text_input::TextInputState;

    const SEC: Duration = Duration::from_secs(1);

    #[derive(Default)]
    struct V {
        name: TextInputState,
        log: Vec<&'static str>,
        /// O render pede o timer de gravação uma vez por mudança.
        unsaved: bool,
        waiting: bool,
        load: bool,
        opacity: f32,
        shown: bool,
    }

    impl View for V {
        fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self> {
            if self.unsaved && !self.waiting {
                self.waiting = true;
                cx.defer(|_, cx| {
                    cx.spawn_timer(2 * SEC, |v: &mut V, cx| {
                        (v.waiting, v.unsaved) = (false, false);
                        v.log.push("gravou");
                        cx.notify();
                    });
                });
            }
            if std::mem::take(&mut self.load) {
                cx.spawn(|| 7, |v: &mut V, n, cx| {
                    assert_eq!(n, 7);
                    v.log.push("carregou");
                    // Uma tarefa que cria outra.
                    cx.spawn(|| (), |v: &mut V, (), _| v.log.push("de novo"));
                });
            }
            self.opacity = cx.animate("op", if self.shown { 1.0 } else { 0.0 }, crate::Transition::ms(200));
            let input = Input::new("nome", &self.name, |v: &mut V| &mut v.name).on_change(|v: &mut V, _, _| v.unsaved = true).render(cx);
            let save = Button::new("ok", "Salvar").on_click(|v: &mut V, _, cx| {
                v.log.push("clicou");
                cx.set_title("salvo");
                cx.close();
            });
            div().flex_col().p(10.0).child(div().w(200.0).child(input)).child(save.render(cx))
        }
    }

    #[test]
    fn o_que_o_render_adia_roda_e_o_timer_segue_o_relogio() {
        let (mut v, mut app) = (V::default(), Headless::new(400.0, 300.0));
        app.click(&mut v, "nome");
        app.type_text(&mut v, "oi");
        assert_eq!((v.name.text(), app.pending_timers()), ("oi", 1), "um timer só");
        app.advance(&mut v, SEC);
        assert!(v.log.is_empty());
        app.advance(&mut v, SEC);
        assert_eq!((v.log.as_slice(), app.pending_timers()), (["gravou"].as_slice(), 0));
    }

    #[test]
    fn tarefas_do_render_chegam_a_view_e_responder_calado_da_prazo() {
        let (mut v, mut app) = (V { load: true, ..V::default() }, Headless::new(400.0, 300.0));
        assert!(app.wait_tasks(&mut v, 5 * SEC));
        assert_eq!(v.log, ["carregou", "de novo"]);
        let reply = app.update(&mut v, |_, cx| cx.responder(|v: &mut V, s: &'static str, _| v.log.push(s)));
        assert!(!app.wait_tasks(&mut v, Duration::from_millis(10)));
        reply.send("respondeu");
        assert!(app.wait_tasks(&mut v, 5 * SEC));
        assert_eq!(v.log.last(), Some(&"respondeu"));
    }

    #[test]
    fn clique_teclas_e_pedidos_a_janela() {
        let (mut v, mut app) = (V::default(), Headless::new(400.0, 300.0));
        app.click(&mut v, "ok");
        assert_eq!((v.log.as_slice(), app.title()), (["clicou"].as_slice(), Some("salvo")));
        assert_eq!(app.take_window_commands(), [WindowCommand::Close]);
        assert!(!app.has_quit() && app.take_window_commands().is_empty());
        app.update(&mut v, |_, cx| {
            cx.bind("cmd-k", |v: &mut V, cx| {
                v.log.push("atalho");
                cx.quit();
            })
        });
        assert!(app.press(&mut v, "cmd-k"));
        assert!(v.log.ends_with(&["atalho"]) && app.has_quit());
        // Copiar e colar não tocam na área de transferência do sistema.
        app.update(&mut v, |v, cx| {
            v.name.set_text("abc");
            cx.focus("nome");
        });
        for k in ["cmd-a", "cmd-c", "end", "cmd-v"] {
            app.press(&mut v, k);
        }
        assert_eq!(v.name.text(), "abcabc");
    }

    #[test]
    fn animacao_anda_com_o_relogio_do_teste() {
        let (mut v, mut app) = (V::default(), Headless::new(400.0, 300.0));
        app.settle(&mut v);
        app.update(&mut v, |v, cx| {
            v.shown = true;
            cx.notify();
        });
        assert_eq!(v.opacity, 0.0);
        app.advance(&mut v, Duration::from_millis(100));
        assert!(v.opacity > 0.0 && v.opacity < 1.0, "{}", v.opacity);
        app.advance(&mut v, Duration::from_millis(200));
        assert_eq!(v.opacity, 1.0);
    }

    #[test]
    #[should_panic(expected = "nunca dormiria")]
    fn app_que_nunca_dorme_e_acusado() {
        Headless::with_render(10.0, 10.0, |_: &mut (), cx| {
            cx.defer(|_, cx| cx.notify());
            div()
        })
        .settle(&mut ());
    }

    #[test]
    fn sinais_e_movimento_andam_com_o_relogio_do_teste() {
        #[derive(Default)]
        struct S {
            label: crate::Signal<String>,
            seen: std::cell::Cell<bool>,
        }
        let mut app = Headless::with_render(200.0, 100.0, |v: &mut S, _| {
            let bar = div().id("barra").w(10.0).h(10.0).enter(crate::Enter::from(100.0, 0.0), crate::Transition::ms(200));
            v.seen.set(true);
            div().flex_col().items_start().child(crate::live_text(&v.label, |s: &String| s.clone()).id("texto")).child(bar)
        });
        let mut v = S::default();
        app.settle(&mut v);
        let x = |app: &Headless<S>, id: &str| app.tree.rect(app.tree.find(id).unwrap());
        assert_eq!(x(&app, "barra").origin.x, 100.0, "entrada no começo");
        app.advance(&mut v, SEC);
        assert_eq!(x(&app, "barra").origin.x, 0.0, "entrada no fim");
        // Sem `cx.notify()`: quem avisa é o sinal.
        app.update(&mut v, |v, _| v.label.set("abcd".into()));
        assert!(v.seen.get() && x(&app, "texto").size.width > 20.0);
    }
}
