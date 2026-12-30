//! Laço principal: bloqueia esperando evento (ou até o próximo prazo de timer,
//! animação ou piscar do cursor); reconstrói/relayout/repinta só se sujo.
use super::measurer::GpuMeasurer;
use super::report::{FrameWork as Dirty, Phases};
use super::{overlay, App, View};
use crate::anim::Animator;
use crate::cx::services::Services;
use crate::cx::{Deferred, Inbox, RenderCx, Tasks, Timers};
use crate::error::Result;
use crate::geometry::Size;
use crate::gfx::{enumerate, BackendInfo, Context, DrawList, FontSpec, Window, WindowOptions, WindowState, HitRegion};
use crate::paint::{GpuCanvas, ImageCache, ShaderCache};
use crate::style::TextStyle;
use crate::theme::Theme;
use crate::tree::motion::Moved;
use crate::tree::Tree;
use std::time::Instant;

pub(super) struct Runner<'c, V> {
    pub ctx: &'c Context,
    /// Serviços instalados na thread (medidor de `cx.measure_text`).
    pub services: std::rc::Rc<Services>,
    /// Escala do medidor dos serviços (segue `scale`).
    pub text_scale: std::rc::Rc<std::cell::Cell<f32>>,
    pub win: Window<'c>,
    pub view: V,
    pub tree: Tree<V>,
    images: ImageCache<'c>,
    pub shaders: ShaderCache<'c>,
    pool: Option<DrawList<'static>>,
    pub theme: Theme,
    backends: Vec<BackendInfo>,
    pub scale: f32,
    pub viewport: Size,
    pub dirty: Dirty,
    show_stats: bool,
    pub vsync: bool,
    /// O último present esperou o vsync (um quadro igual ao da tela não é apresentado).
    pub paced: bool,
    phases: Phases,
    /// O último present foi ocluído (ver `Window::occluded`): o vsync não está freando.
    pub occluded: bool,
    pub animator: Animator,
    pub timers: Timers,
    /// Tarefas em segundo plano aguardando resultado.
    pub tasks: Tasks,
    /// Mensagens de outras threads (`App::mailbox`).
    pub inbox: Option<Inbox<V>>,
    /// Rolagens pedidas por handlers, aplicadas depois do layout do frame.
    pub scrolls: Vec<crate::cx::ScrollRequest>,
    /// Reconstrução pedida para um instante (animação, `request_redraw_in`).
    pub wake: Option<Instant>,
    /// Próxima troca do cursor piscando (só repinta).
    pub blink: Option<Instant>,
    /// Próximo quadro de shader animado (só repinta: o `time` sai na pintura).
    pub repaint: Option<Instant>,
    /// Pedidos de `cx.capture_frame`.
    pub captures: super::Captures,
    /// Arraste de seleção parado fora do editor.
    pub drag_repeat: crate::input::DragRepeat,
    /// Maximizada/fullscreen/foco (para a `TitleBar`).
    pub window_state: WindowState,
    /// Últimas regiões publicadas (só republica se mudarem).
    pub regions: Vec<HitRegion>,
    /// Último modo secreto enviado à janela (`sync_text_input`).
    pub text_secret: bool,
    /// O movimento reduzido acompanha o sistema (o app não fixou um valor).
    pub motion_follows_system: bool,
    /// Muda a cada troca de tema (invalida `cx.memo`).
    pub theme_rev: u64,
    /// Último tema escuro do sistema conhecido (`cx.system_dark()`).
    pub system_dark: bool,
    /// Par (claro, escuro) seguido quando o tema do sistema muda (`App::system_theme`).
    pub system_theme: Option<(Theme, Theme)>,
    /// Cross-fade de tema em curso (`start_theme_fade`).
    pub theme_fade: super::theme_fade::ThemeFader,
}

pub(super) fn run<V: View>(mut app: App, options: WindowOptions, view: V) -> Result<()> {
    let ctx = std::rc::Rc::new(Context::new(app.backend)?);
    let system_dark = crate::gfx::system_dark();
    if let Some((light, dark)) = &app.system_theme {
        app.theme = if system_dark { dark.clone() } else { light.clone() };
    }
    super::fonts::install(&ctx, &app.font_dirs, &mut app.theme);
    if let Some((light, dark)) = app.system_theme.as_mut() {
        // Mesma reserva de família do tema inicial, já com as fontes do app somadas.
        light.typography.family = super::fonts::pick_family(light.typography.family, |f| ctx.has_font_family(f));
        dark.typography.family = super::fonts::pick_family(dark.typography.family, |f| ctx.has_font_family(f));
    }
    let win = Window::new(&ctx, &options)?;
    if let Some(f) = app.on_window {
        f(win.native_handle());
    }
    let mut inbox = app.inbox.and_then(|b| b.downcast::<Inbox<V>>().ok()).map(|b| *b);
    if let Some(i) = inbox.as_mut() {
        i.attach(win.waker());
    }
    let text_scale = std::rc::Rc::new(std::cell::Cell::new(win.scale()));
    let measurer = super::measurer::SharedGpuMeasurer { ctx: ctx.clone(), scale: text_scale.clone() };
    let services = std::rc::Rc::new(Services::new(measurer, app.theme.typography.family));
    // Desinstala depois do `Runner` e antes do último `Rc` do contexto cair.
    let _services = crate::cx::services::install(services.clone());
    let mut r = Runner {
        services,
        text_scale,
        ctx: &ctx,
        scale: win.scale(),
        viewport: win.logical_size(),
        win,
        view,
        tree: Tree::new(),
        images: ImageCache::new(&ctx),
        shaders: ShaderCache::new(&ctx),
        pool: Some(DrawList::new()),
        theme: app.theme,
        backends: enumerate(),
        dirty: Dirty::Rebuild,
        show_stats: app.show_stats,
        vsync: app.vsync,
        paced: app.vsync,
        phases: Phases::new(),
        occluded: false,
        animator: Animator::default(),
        timers: Timers::default(),
        tasks: Tasks::default(),
        inbox,
        scrolls: Vec::new(),
        wake: None,
        blink: None,
        repaint: None,
        captures: Default::default(),
        drag_repeat: Default::default(),
        window_state: WindowState::default(),
        regions: Vec::new(),
        text_secret: false,
        motion_follows_system: app.reduce_motion.is_none(),
        theme_rev: 0,
        system_dark,
        system_theme: app.system_theme,
        theme_fade: Default::default(),
    };
    r.window_state = r.win.state();
    r.services.window.set(r.win.raw());
    r.animator.set_reduce_motion(app.reduce_motion.unwrap_or_else(crate::gfx::system_reduce_motion));
    r.tree.set_reduce_motion(r.animator.reduce_motion());
    r.tree.keymap.apply(app.keymap_ops);
    loop {
        if !r.frame() {
            return Ok(());
        }
        let mut next = match r.deadline() {
            None => Some(r.win.wait_event()?),
            Some(t) => r.win.wait_event_timeout(t.saturating_duration_since(Instant::now()))?,
        };
        while let Some(ev) = next {
            if !r.handle(ev) {
                return Ok(());
            }
            next = r.win.poll_event();
        }
        if !r.tick(Instant::now()) {
            return Ok(());
        }
    }
}

impl<V> Drop for Runner<'_, V> {
    fn drop(&mut self) {
        // A janela cai logo depois: `cx.window_placement()` passa a devolver `None`.
        self.services.window.set(std::ptr::null_mut());
    }
}

impl<V: View> Runner<'_, V> {
    pub fn mark(&mut self, d: Dirty) {
        self.dirty = self.dirty.max(d);
    }

    fn base_text(&self) -> TextStyle {
        let t = &self.theme.typography;
        TextStyle { font: FontSpec::new(t.family, 400, false), size: t.sm, color: self.theme.foreground, wrap: true, max_lines: None }
    }

    /// Chama `View::render` com foco e animações; agenda o próximo frame se algo anima.
    /// Devolve o que o render adiou (`cx.defer`).
    fn render(&mut self, now: Instant, measurer: &mut GpuMeasurer<'_>) -> Vec<Deferred<V>> {
        self.animator.begin();
        self.step_theme_fade(now);
        let base = self.base_text();
        let mut cx = RenderCx::new(&self.theme, self.ctx.backend(), &self.backends, self.ctx.stats(), &mut self.animator)
            .with_focus(self.tree.focus_info());
        cx.now = now;
        cx.report = self.phases.report;
        cx.system_dark = self.system_dark;
        cx.window = self.window_state;
        cx.theme_rev = self.theme_rev;
        cx.scale = self.scale;
        cx.waker = self.win.waker();
        cx.load_tree_state(&self.tree, self.viewport);
        let root = self.view.render(&mut cx);
        let wake = cx.wake;
        let waker = cx.waker.clone();
        let scrolls = std::mem::take(&mut cx.scroll_requests);
        let deferred = std::mem::take(&mut cx.deferred);
        let focus = cx.focus_request;
        for req in std::mem::take(&mut cx.tasks) {
            self.tasks.submit(req, &waker);
        }
        self.phases.report.view = self.phases.lap();
        self.tree.rebuild(root, &base, self.viewport, measurer);
        self.tree.focus_from_render(focus);
        self.scrolls.extend(scrolls);
        let next = self.animator.next_frame();
        self.animator.end();
        let wake = match next {
            // Animações lentas (`fps`): o próximo quadro vem por timer, sem vsync contínuo.
            Some(d) if !d.is_zero() => Some(wake.map_or(now + d, |w| w.min(now + d))),
            _ => wake,
        };
        if let Some(w) = wake {
            self.wake = Some(self.wake.map_or(w, |x| x.min(w)));
        }
        if next == Some(std::time::Duration::ZERO) {
            self.request_frame(now);
        }
        deferred
    }

    /// Começa um cross-fade do tema mostrado agora (mesmo no meio de outro fade) até `to`.
    pub(super) fn start_theme_fade(&mut self, to: Theme) {
        if self.theme_fade.start(&self.theme, to) {
            self.mark(Dirty::Rebuild);
        }
    }

    /// Avança o fade (entre `Animator::begin` e `end`).
    fn step_theme_fade(&mut self, now: Instant) {
        if let Some(theme) = self.theme_fade.step(&mut self.animator, now) {
            self.services.family.set(theme.typography.family);
            self.theme = theme;
            self.theme_rev += 1;
        }
    }

    /// Liga o modo secreto da janela (sem IME / entrada segura) só enquanto o foco está
    /// num campo de senha; o core ignora chamadas repetidas.
    fn sync_text_input(&mut self) {
        let secret = self.tree.focused_secret_field();
        if secret != self.text_secret {
            self.text_secret = secret;
            self.win.set_text_input_secret(secret);
        }
    }

    /// Publica as regiões da barra customizada se mudaram desde o último layout.
    fn publish_regions(&mut self) {
        let mut fresh = Vec::with_capacity(self.regions.len());
        self.tree.hit_regions(&mut fresh);
        if fresh != self.regions {
            self.win.set_hit_regions(&fresh);
            self.regions = fresh;
        }
    }

    /// Faz o mínimo necessário para o estado sujo e apresenta. `false` = encerrar.
    fn frame(&mut self) -> bool {
        if self.dirty == Dirty::Clean || self.viewport.width < 1.0 || self.viewport.height < 1.0 {
            return true;
        }
        let mut deferred = Vec::new();
        let now = Instant::now();
        self.phases.begin(self.dirty);
        let mut measurer = GpuMeasurer { ctx: self.ctx, scale: self.scale };
        match self.dirty {
            Dirty::Rebuild => {
                deferred = self.render(now, &mut measurer);
                self.shaders.prepare(&self.tree);
            }
            Dirty::Relayout => self.tree.relayout(self.viewport, &mut measurer),
            _ => {}
        }
        for r in std::mem::take(&mut self.scrolls) {
            self.tree.apply_scroll(r);
        }
        crate::live::take_pending();
        let step = self.tree.run_motion(now, &mut measurer);
        if self.dirty != Dirty::Repaint || step.moved > Moved::Paint {
            self.publish_regions();
        }
        self.phases.report.layout = self.phases.lap();
        self.dirty = Dirty::Clean;
        // Listas virtuais roladas por código mudam os itens: reconstrói no próximo frame.
        // Overlay abriu/fechou e moveu o foco: renderiza de novo com o foco novo.
        if self.tree.take_scroll_rerender() | self.tree.take_focus_moved() {
            self.mark(Dirty::Rebuild);
        }
        let visible = self.tree.take_visible();
        if let Some(cx) = run_after_layout(&mut self.view, visible, deferred)
            && !self.apply(cx) {
                return false;
            }
        self.sync_text_input();
        self.blink = self.tree.next_blink(now);
        self.tree.resolve_icons(self.scale);
        self.images.prepare(&self.tree);
        let mut list = self.pool.take().unwrap_or_default().recycle();
        let (animated, missed) = {
            let mut canvas = GpuCanvas::new(&mut list, self.ctx, &self.images, self.scale).with_shaders(&self.shaders);
            self.tree.paint_at(&mut canvas, now);
            if self.show_stats {
                overlay::paint(&mut canvas, self.ctx, &self.phases.report, &self.theme, self.viewport);
            }
            if let Some(e) = canvas.error {
                eprintln!("higanbana-gpui: frame: {e}");
            }
            (canvas.animated, canvas.missed)
        };
        self.phases.report.paint = self.phases.lap();
        let settled = self.dirty == Dirty::Clean && missed.is_empty();
        let shot = self.captures.due(settled).then(|| self.win.present_and_capture(self.theme.background, &list, self.vsync));
        let drawn = match &shot {
            Some(_) => 1.0,
            None => self.win.draw(self.theme.background, &list, self.vsync).unwrap_or_else(|e| {
                eprintln!("higanbana-gpui: present: {e}");
                0.0
            }),
        };
        self.occluded = self.win.occluded();
        self.paced = self.vsync && drawn > 0.0;
        self.phases.report.present = self.phases.lap();
        (self.phases.report.nodes, self.phases.report.reused) = (self.tree.len() as u32, self.tree.reused);
        self.phases.end(drawn);
        self.pool = Some(list.recycle());
        self.after_shaders(animated, missed, now);
        self.schedule_motion(step.next, now);
        if let Some(img) = shot {
            let cx = self.captures.deliver(&mut self.view, &img);
            if !self.apply(cx) {
                return false;
            }
        }
        self.schedule_dirty(now);
        crate::paint::cache::end_frame();
        true
    }
}

/// Roda o que esperava o layout: primeiro `on_visible`, depois `cx.defer` (o último a pedir
/// foco vence). `None` = nada rodou.
pub(crate) fn run_after_layout<V>(view: &mut V, visible: Vec<crate::element::VisibleHandler<V>>, deferred: Vec<Deferred<V>>) -> Option<crate::cx::EventCx> {
    if visible.is_empty() && deferred.is_empty() {
        return None;
    }
    let mut cx = crate::cx::EventCx::default();
    for f in visible {
        f(view, &mut cx);
    }
    for f in deferred {
        f(view, &mut cx);
    }
    Some(cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cx::EventCx;

    #[test]
    fn deferred_runs_once_after_visible_with_a_full_event_cx() {
        let theme = Theme::dark();
        let mut anim = Animator::default();
        let mut cx: RenderCx<'_, Vec<&str>> =
            RenderCx::new(&theme, crate::gfx::BackendKind::Auto, &[], crate::gfx::Stats::default(), &mut anim);
        cx.defer(|v, cx| {
            v.push("adiado");
            cx.focus("campo");
        });
        assert!(cx.wake.is_none(), "adiar não pede quadro");
        let mut v = Vec::new();
        let ecx = run_after_layout(&mut v, vec![Box::new(|v: &mut Vec<&str>, _: &mut EventCx| v.push("visível"))], cx.deferred).unwrap();
        assert_eq!(v, ["visível", "adiado"]);
        assert!(ecx.focus.is_some() && !ecx.notified);
        assert!(run_after_layout(&mut v, Vec::new(), Vec::new()).is_none(), "sem nada adiado, nada a aplicar");
    }
}
