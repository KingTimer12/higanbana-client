//! Contexto de `View::render`: tema, backends, foco e animações.
use crate::anim::{Animatable, Animator, Transition};
use crate::element::ElementId;
use crate::gfx::{BackendInfo, BackendKind, Stats, Waker, WindowState};
use crate::theme::Theme;
use std::marker::PhantomData;
use std::time::{Duration, Instant};

/// Estado de foco visto pelo render.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FocusInfo {
    pub focused: Option<ElementId>,
    /// O foco veio do teclado (Tab): mostrar o anel de foco.
    pub visible: bool,
}

/// Função de `RenderCx::defer`.
pub(crate) type Deferred<V> = Box<dyn FnOnce(&mut V, &mut super::EventCx)>;

/// Contexto de `View::render`.
pub struct RenderCx<'a, V: ?Sized> {
    pub(crate) theme: &'a Theme,
    pub(crate) backend: BackendKind,
    pub(crate) backends: &'a [BackendInfo],
    pub(crate) stats: Stats,
    pub(crate) focus: FocusInfo,
    pub(crate) now: Instant,
    pub(crate) system_dark: bool,
    pub(crate) animator: &'a mut Animator,
    /// Próximo instante em que a view pediu para ser reconstruída.
    pub(crate) wake: Option<Instant>,
    pub(crate) window: WindowState,
    /// Área cliente em pixels lógicos.
    pub(crate) viewport: crate::geometry::Size,
    /// Pixels físicos por pixel lógico (DPI da janela).
    pub(crate) scale: f32,
    pub(crate) waker: Waker,
    /// Tarefas pedidas durante o render (enviadas ao pool depois dele).
    pub(crate) tasks: Vec<super::task::TaskReq>,
    /// Rolagem do último layout: `(id, deslocamento, máximo)`.
    pub(crate) scroll: Vec<(ElementId, f32, f32)>,
    /// Comprimento visível no eixo que rola e tamanho visível de cada contêiner de rolagem.
    pub(crate) scroll_view: Vec<(ElementId, f32, crate::geometry::Size)>,
    /// `(id, deslocamento, máximo)` em x e y dos contêineres `scroll_xy`.
    pub(crate) scroll_xy: Vec<(ElementId, crate::geometry::Point, crate::geometry::Point)>,
    /// Caixas dos elementos com `track_bounds` no último layout.
    pub(crate) bounds: Vec<(ElementId, crate::geometry::Rect)>,
    /// Elementos com `on_hover` sob o mouse.
    pub(crate) hovered: Vec<ElementId>,
    /// Arraste de elemento em curso.
    pub(crate) drag: Option<crate::input::DragInfo>,
    pub(crate) file_drag: Option<crate::input::FileDragInfo>,
    /// Rolagens pedidas no render (aplicadas depois do layout deste frame).
    pub(crate) scroll_requests: Vec<super::ScrollRequest>,
    /// `defer`: rodam depois do layout deste frame.
    pub(crate) deferred: Vec<Deferred<V>>,
    /// `request_focus`: aplicado depois do layout deste frame.
    pub(crate) focus_request: Option<ElementId>,
    pub(crate) _view: PhantomData<fn(&mut V)>,
}

impl<'a, V: ?Sized> RenderCx<'a, V> {
    pub fn new(theme: &'a Theme, backend: BackendKind, backends: &'a [BackendInfo], stats: Stats, animator: &'a mut Animator) -> Self {
        Self { theme, backend, backends, stats, focus: FocusInfo::default(), now: Instant::now(), system_dark: false, animator, wake: None, window: WindowState::default(), viewport: crate::geometry::Size::default(), scale: 1.0, waker: Waker::noop(), tasks: Vec::new(), scroll_view: Vec::new(), scroll_xy: Vec::new(), bounds: Vec::new(), hovered: Vec::new(), drag: None, file_drag: None, scroll_requests: Vec::new(), deferred: Vec::new(), focus_request: None, scroll: Vec::new(), _view: PhantomData }
    }

    pub(crate) fn with_focus(mut self, focus: FocusInfo) -> Self {
        self.focus = focus;
        self
    }

    /// Carrega de `tree` o que o `App` passa a cada render: rolagem, caixas
    /// (`track_bounds`), hover, arraste e o tamanho da janela. Para renders fora do `App`
    /// (benches, testes de layout); [`testing::Headless`](crate::testing::Headless) faz isso e
    /// também roda o que o render adiou.
    pub fn load_tree_state(&mut self, tree: &crate::tree::Tree<V>, viewport: crate::geometry::Size)
    where
        V: Sized,
    {
        (self.scroll, self.scroll_view, self.scroll_xy) = tree.scroll_info();
        self.bounds = tree.tracked_bounds();
        self.hovered = tree.hovered_ids();
        self.drag = tree.drag_info();
        self.file_drag = tree.file_drag_info();
        self.viewport = viewport;
    }

    /// Acorda o app de outra thread (ex.: `video::Player` com quadro novo).
    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    /// Como `EventCx::spawn`: `work` no pool, `done` na UI com a view.
    pub fn spawn<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut V, T, &mut super::EventCx) + 'static,
    ) -> super::TaskId
    where
        V: Sized + 'static,
    {
        let req = super::task::request(work, done);
        let id = req.id;
        self.tasks.push(req);
        id
    }

    /// Roda `f` com a view e um `EventCx` logo depois do layout deste frame, antes de pintar:
    /// o que o render não pode fazer (timer, foco, título, mudar o estado). Sozinho não pede
    /// outro quadro, mas `cx.notify()` dentro dele reconstrói: chame só quando algo mudou,
    /// senão o render seguinte adia de novo e o app nunca dorme.
    pub fn defer(&mut self, f: impl FnOnce(&mut V, &mut super::EventCx) + 'static) {
        self.deferred.push(Box::new(f));
    }

    /// Foca `id` depois do layout deste frame (o elemento pode estar nascendo agora). Vence o
    /// `autofocus` de um overlay que abre no mesmo frame. Peça uma vez (ex.: com um
    /// `std::mem::take` na view): pedido em todo render, o foco não sai mais dali.
    pub fn request_focus(&mut self, id: impl Into<ElementId>) {
        self.focus_request = Some(id.into());
    }

    /// Deslocamento do contêiner de rolagem `id` no último layout.
    pub fn scroll_offset(&self, id: impl Into<ElementId>) -> f32 {
        let id = id.into();
        self.scroll.iter().find(|s| s.0 == id).map_or(0.0, |s| s.1)
    }

    /// Rola o contêiner `id` para `offset` depois do layout deste frame (ex.: voltar
    /// à posição salva ao reabrir uma tela). Preso ao máximo.
    pub fn scroll_to(&mut self, id: impl Into<ElementId>, offset: f32) {
        self.scroll_requests.push(super::ScrollRequest::To(id.into(), offset));
    }

    /// O mouse está sobre o elemento `id` (que precisa de `on_hover`; um handler
    /// que só chama `cx.notify()` basta para reconstruir na entrada e na saída).
    pub fn is_hovered(&self, id: impl Into<ElementId>) -> bool {
        self.hovered.contains(&id.into())
    }

    /// Arraste em curso (`draggable` passou do limiar): payload, posição do mouse e o
    /// alvo que aceita sob ele. Desenhe o preview com `overlay(Anchor::at(d.position), ..)`
    /// e destaque `d.over`. Durante o arraste a view é reconstruída a cada movimento.
    pub fn drag(&self) -> Option<&crate::input::DragInfo> {
        self.drag.as_ref()
    }

    /// Arquivos do SO sendo arrastados sobre a janela: caminhos, posição e o alvo com
    /// `on_file_drop` sob o ponteiro (destaque `over == Some(id)`).
    pub fn file_drag(&self) -> Option<&crate::input::FileDragInfo> {
        self.file_drag.as_ref()
    }

    /// Caixa do elemento `id` (marcado com `track_bounds`) no último layout.
    pub fn bounds(&self, id: impl Into<ElementId>) -> Option<crate::geometry::Rect> {
        let id = id.into();
        self.bounds.iter().find(|s| s.0 == id).map(|s| s.1)
    }

    /// Comprimento visível do contêiner de rolagem `id` no eixo que rola (largura em
    /// `scroll_x`, altura em `scroll` e `scroll_xy`) no último layout.
    pub fn scroll_view(&self, id: impl Into<ElementId>) -> Option<f32> {
        let id = id.into();
        self.scroll_view.iter().find(|s| s.0 == id).map(|s| s.1)
    }

    /// Tamanho visível (largura e altura) do contêiner de rolagem `id` no último layout.
    pub fn scroll_view_size(&self, id: impl Into<ElementId>) -> Option<crate::geometry::Size> {
        let id = id.into();
        self.scroll_view.iter().find(|s| s.0 == id).map(|s| s.2)
    }

    /// Deslocamento `(x, y)` do contêiner `scroll_xy` `id` no último layout (zero se não
    /// for `scroll_xy`; nos de um eixo use `scroll_offset`).
    pub fn scroll_offset_xy(&self, id: impl Into<ElementId>) -> crate::geometry::Point {
        let id = id.into();
        self.scroll_xy.iter().find(|s| s.0 == id).map_or(crate::geometry::Point::default(), |s| s.1)
    }

    /// Rolagem máxima `(x, y)` do contêiner `scroll_xy` `id` no último layout.
    pub fn scroll_max_xy(&self, id: impl Into<ElementId>) -> crate::geometry::Point {
        let id = id.into();
        self.scroll_xy.iter().find(|s| s.0 == id).map_or(crate::geometry::Point::default(), |s| s.2)
    }

    /// Como `scroll_to`, nos dois eixos de um `scroll_xy`.
    pub fn scroll_to_xy(&mut self, id: impl Into<ElementId>, offset: crate::geometry::Point) {
        self.scroll_requests.push(super::ScrollRequest::ToXY(id.into(), offset));
    }

    /// Rolagem máxima do contêiner `id` no último layout (0 = não rola).
    pub fn scroll_max(&self, id: impl Into<ElementId>) -> f32 {
        let id = id.into();
        self.scroll.iter().find(|s| s.0 == id).map_or(0.0, |s| s.2)
    }

    /// Maximizada, fullscreen, com foco...
    /// Tamanho da área cliente em pixels lógicos (layout que depende da janela).
    pub fn viewport(&self) -> crate::geometry::Size {
        self.viewport
    }

    /// Pixels físicos por pixel lógico (125% de DPI = 1.25).
    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn window_state(&self) -> WindowState {
        self.window
    }

    /// O sistema está no tema escuro (atualizado a cada `Event::Appearance`).
    pub fn system_dark(&self) -> bool {
        self.system_dark
    }

    pub fn theme(&self) -> &'a Theme {
        self.theme
    }

    /// Backend ativo.
    pub fn backend(&self) -> BackendKind {
        self.backend
    }

    /// Backends disponíveis nesta máquina.
    pub fn backends(&self) -> &'a [BackendInfo] {
        self.backends
    }

    /// Estatísticas do último frame.
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Instante deste render (o mesmo para todas as animações do frame).
    pub fn now(&self) -> Instant {
        self.now
    }

    /// O elemento `id` tem o foco?
    pub fn is_focused(&self, id: impl Into<ElementId>) -> bool {
        self.focus.focused == Some(id.into())
    }

    /// Foco atual e se o anel de foco deve aparecer (navegação por teclado).
    pub fn focus(&self) -> FocusInfo {
        self.focus
    }

    /// Valor animado de `key` rumo a `target`; a primeira consulta já devolve `target`.
    /// Enquanto anima, o app reconstrói a cada frame; depois volta a dormir.
    pub fn animate(&mut self, key: impl Into<ElementId>, target: f32, transition: Transition) -> f32 {
        self.animator.value(key.into(), target, target, transition, self.now)
    }

    /// Como `animate`, mas a primeira consulta parte de `from` (animação de entrada).
    pub fn animate_from(&mut self, key: impl Into<ElementId>, from: f32, target: f32, transition: Transition) -> f32 {
        self.animator.value(key.into(), from, target, transition, self.now)
    }

    /// `animate` para cor, ponto, tamanho ou retângulo.
    pub fn animate_value<T: Animatable>(&mut self, key: impl Into<ElementId>, target: T, transition: Transition) -> T {
        self.animator.animate(key.into(), target, target, transition, self.now)
    }

    /// `animate_from` para qualquer `Animatable`.
    pub fn animate_value_from<T: Animatable>(&mut self, key: impl Into<ElementId>, from: T, target: T, transition: Transition) -> T {
        self.animator.animate(key.into(), from, target, transition, self.now)
    }

    /// Presença 0..1 de algo que aparece/some (entra de 0, sai animando até 0).
    /// `None` = não renderizar (invisível e saída concluída).
    pub fn presence(&mut self, key: impl Into<ElementId>, visible: bool, transition: Transition) -> Option<f32> {
        self.animator.presence(key.into(), visible, transition, self.now)
    }

    /// Progresso 0..1 que se repete para sempre (spinners, pulsos). Força `Repeat::Forever`;
    /// para de gerar frames assim que o render deixa de consultar `key`. Com
    /// `reduce_motion` fica parado em 1.0 e não pede frames.
    pub fn animate_loop(&mut self, key: impl Into<ElementId>, transition: Transition) -> f32 {
        let t = transition.repeat(crate::anim::Repeat::Forever);
        self.animator.value(key.into(), 0.0, 1.0, t, self.now)
    }

    /// Tamanho de `text` numa linha em `size` px lógicos (peso 400), com o medidor do
    /// frame. `family` `None` = família do tema. Passa pelo cache de texto moldado.
    pub fn measure_text(&self, text: &str, size: f32, family: Option<&str>) -> crate::geometry::Size {
        super::services::measure_text(text, size, Some(family.unwrap_or(self.theme.typography.family)))
    }

    /// Movimento reduzido ligado (`App::reduce_motion`/`EventCx::set_reduce_motion`):
    /// `animate*` e `presence` já tratam; útil para trocar um efeito por outro estático.
    pub fn reduce_motion(&self) -> bool {
        self.animator.reduce_motion()
    }

    /// Reconstrói de novo depois de `delay` (ex.: relógio, piscar algo).
    pub fn request_redraw_in(&mut self, delay: Duration) {
        let at = self.now + delay;
        self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
    }

    /// Reconstrói no próximo frame.
    pub fn request_animation_frame(&mut self) {
        self.request_redraw_in(Duration::ZERO);
    }
}
