//! Contexto de handlers: marca a view suja e enfileira pedidos ao app.
use super::task::TaskId;
use super::timer::{TimerFn, TimerId};
use crate::element::ElementId;
use crate::gfx::BackendKind;
use crate::theme::Theme;
use std::any::Any;
use std::time::Duration;

/// Pedido de foco feito por um handler (aplicado depois dele).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusRequest {
    Focus(ElementId),
    Blur,
    Next,
    Prev,
}

/// Pedido de rolagem feito por um handler (aplicado depois do layout do frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollRequest {
    To(ElementId, f32),
    /// Os dois eixos (de um contêiner `scroll_xy`).
    ToXY(ElementId, crate::geometry::Point),
    IntoView(ElementId, ElementId),
}

/// Quem pediu o quadro, com o tipo da view apagado.
pub(crate) type CaptureFn = Box<dyn FnOnce(&mut dyn Any, crate::error::Result<crate::gfx::FrameImage>, &mut EventCx)>;

/// Contexto entregue a todo handler (`on_click`, `on_key_down`, timers...).
#[derive(Default)]
pub struct EventCx {
    pub(crate) notified: bool,
    pub(crate) switch_to: Option<BackendKind>,
    /// Tema pedido por `set_theme` e se a troca tem cross-fade.
    pub(crate) theme: Option<(Theme, bool)>,
    pub(crate) system_theme: Option<(Theme, Theme)>,
    pub(crate) quit: bool,
    pub(crate) stopped: bool,
    pub(crate) focus: Option<FocusRequest>,
    pub(crate) animation_frame: bool,
    pub(crate) timers: Vec<(Duration, TimerId, TimerFn)>,
    pub(crate) cancelled: Vec<TimerId>,
    pub(crate) window_commands: Vec<crate::gfx::WindowCommand>,
    pub(crate) title: Option<String>,
    pub(crate) tasks: Vec<super::task::TaskReq>,
    pub(crate) cancelled_tasks: Vec<super::task::TaskId>,
    pub(crate) scroll_requests: Vec<ScrollRequest>,
    pub(crate) reduce_motion: Option<bool>,
    pub(crate) keymap_ops: Vec<crate::input::KeymapOp>,
    pub(crate) captures: Vec<CaptureFn>,
    /// Enter num campo de texto de uma linha sem `on_submit` próprio: o `Form` envia.
    pub(crate) field_enter: bool,
}

impl EventCx {
    /// O estado mudou: reconstrói a árvore no próximo frame.
    pub fn notify(&mut self) {
        self.notified = true;
    }

    pub fn is_notified(&self) -> bool {
        self.notified
    }

    /// Minimizar, maximizar, fechar, fullscreen (aplicado depois do handler).
    pub fn window_command(&mut self, c: crate::gfx::WindowCommand) {
        self.window_commands.push(c);
    }

    /// Posição atual da janela para salvar (ex.: em `View::on_close`) e devolver em
    /// `WindowOptions::placement` na próxima sessão. `None` fora do laço do app.
    pub fn window_placement(&self) -> Option<crate::gfx::WindowPlacement> {
        super::services::window_placement()
    }

    /// Abre `url` no app padrão (navegador, e-mail...). Erros (URL sem esquema, `file:`,
    /// SO recusou) vão para o log; use `gfx::open_url` para tratá-los.
    pub fn open_url(&mut self, url: &str) {
        if let Err(e) = crate::gfx::open_url(url) {
            eprintln!("higanbana-gpui: abrir {url:?} falhou: {e}");
        }
    }

    /// Mostra `path` selecionado no Explorer/Finder. Erros vão para o log; use
    /// `gfx::reveal_path` para tratá-los.
    pub fn reveal_path(&mut self, path: impl AsRef<std::path::Path>) {
        let path = path.as_ref();
        if let Err(e) = crate::gfx::reveal_path(path) {
            eprintln!("higanbana-gpui: mostrar {} falhou: {e}", path.display());
        }
    }

    /// Troca o título da janela (aplicado depois do handler).
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.title = Some(title.into());
    }

    /// Para a propagação de teclas/caracteres para os ancestrais.
    pub fn stop_propagation(&mut self) {
        self.stopped = true;
    }

    pub fn propagation_stopped(&self) -> bool {
        self.stopped
    }

    /// Troca o backend de GPU depois do handler (sem fechar a janela).
    pub fn switch_backend(&mut self, kind: BackendKind) {
        self.switch_to = Some(kind);
        self.notified = true;
    }

    /// Substitui o tema do app por um fixo (deixa de seguir o tema do sistema), com o mesmo
    /// cross-fade da troca do sistema (250 ms; na hora com movimento reduzido).
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = Some((theme, true));
        self.notified = true;
    }

    /// `set_theme` sem cross-fade (ex.: prévia ao vivo num editor de temas, tema lido do disco
    /// ao abrir).
    pub fn set_theme_now(&mut self, theme: Theme) {
        self.theme = Some((theme, false));
        self.notified = true;
    }

    /// Volta a seguir o tema do sistema com este par (cross-fade até o que vale agora);
    /// ver `App::system_theme`.
    pub fn set_system_theme(&mut self, light: Theme, dark: Theme) {
        self.system_theme = Some((light, dark));
        self.notified = true;
    }

    /// O sistema está no tema escuro agora (consulta o SO na hora).
    pub fn system_dark(&self) -> bool {
        crate::gfx::system_dark()
    }

    /// Tamanho de `text` numa linha em `size` px lógicos (peso 400), com o medidor do
    /// app. `family` `None` = família do tema. Fora do app (sem medidor) devolve zero.
    pub fn measure_text(&self, text: &str, size: f32, family: Option<&str>) -> crate::geometry::Size {
        super::services::measure_text(text, size, family)
    }

    /// Copia `text` para a área de transferência (na hora, não depois do handler).
    pub fn clipboard_set_text(&mut self, text: &str) {
        super::services::with_clipboard(|c| c.set_text(text));
    }

    /// Texto atual da área de transferência (`None` se vazia ou sem texto).
    pub fn clipboard_get_text(&mut self) -> Option<String> {
        super::services::with_clipboard(|c| c.get_text())
    }

    /// Grava um `ClipboardItem` com todos os formatos (texto, HTML, TSV) de uma vez.
    pub fn clipboard_write(&mut self, item: &crate::text_input::ClipboardItem) {
        super::services::with_clipboard(|c| c.write(item));
    }

    /// Lê a área de transferência como `ClipboardItem`.
    pub fn clipboard_read(&mut self) -> Option<crate::text_input::ClipboardItem> {
        super::services::with_clipboard(|c| c.read())
    }

    /// Liga/desliga o movimento reduzido: animações vão direto ao alvo (ver `Animator`).
    pub fn set_reduce_motion(&mut self, on: bool) {
        self.reduce_motion = Some(on);
        self.notified = true;
    }

    /// Liga um atalho da janela depois do handler (`"cmd-k"`, `"f5"`; ver `Keystroke::parse`).
    /// Troca o comando anterior da mesma combinação. Entra em pânico com texto inválido.
    /// `V` tem de ser o tipo da view do app, senão o pedido é ignorado.
    pub fn bind<V: 'static>(&mut self, keystroke: &str, cmd: impl Fn(&mut V, &mut EventCx) + 'static) {
        self.bind_in(crate::input::BindScope::Always, keystroke, cmd);
    }

    /// `bind` com alcance: `BindScope::OutsideModals` não dispara com um diálogo aberto.
    pub fn bind_in<V: 'static>(&mut self, scope: crate::input::BindScope, keystroke: &str, cmd: impl Fn(&mut V, &mut EventCx) + 'static) {
        let ks = crate::input::parse_or_panic(keystroke);
        let cmd: crate::input::Command<V> = std::rc::Rc::new(cmd);
        self.keymap_ops.push(crate::input::KeymapOp::Bind(ks, scope, Box::new(cmd)));
    }

    /// Remove o atalho ligado a `keystroke` (texto inválido é ignorado).
    pub fn unbind(&mut self, keystroke: &str) {
        if let Ok(ks) = crate::input::Keystroke::parse(keystroke) {
            self.keymap_ops.push(crate::input::KeymapOp::Unbind(ks));
        }
    }

    /// Pede para fechar como o botão da janela: passa por `View::on_close`, que pode salvar ou
    /// vetar. É o que um item "Sair" costuma querer; `quit` encerra sem perguntar.
    pub fn close(&mut self) {
        self.window_command(crate::gfx::WindowCommand::Close);
    }

    /// Fecha a janela e encerra `App::run` na hora, sem passar por `View::on_close` (ver `close`).
    pub fn quit(&mut self) {
        self.quit = true;
    }

    /// Move o foco para o elemento `id` (precisa ser `.focusable()`).
    pub fn focus(&mut self, id: impl Into<ElementId>) {
        self.focus = Some(FocusRequest::Focus(id.into()));
    }

    /// Tira o foco de qualquer elemento.
    pub fn blur(&mut self) {
        self.focus = Some(FocusRequest::Blur);
    }

    /// Foco no próximo/anterior focável, como Tab/Shift+Tab.
    pub fn focus_next(&mut self) {
        self.focus = Some(FocusRequest::Next);
    }

    pub fn focus_prev(&mut self) {
        self.focus = Some(FocusRequest::Prev);
    }

    /// Reconstrói de novo no próximo frame (~16 ms), mesmo sem evento.
    pub fn request_animation_frame(&mut self) {
        self.animation_frame = true;
    }

    /// Roda `f` uma vez depois de `delay` (ex.: fechar toast, debounce).
    /// O laço só acorda para isso; ocioso continua sem gastar CPU.
    pub fn spawn_timer<V: 'static>(&mut self, delay: Duration, f: impl FnOnce(&mut V, &mut EventCx) + 'static) -> TimerId {
        let id = TimerId::next();
        let erased: TimerFn = Box::new(move |v: &mut dyn Any, cx: &mut EventCx| {
            if let Some(v) = v.downcast_mut::<V>() {
                f(v, cx);
            }
        });
        self.timers.push((delay, id, erased));
        id
    }

    /// Fotografa a janela: `done` recebe os pixels do próximo quadro, já com o que este handler
    /// mudou. Serve para testes visuais e relatos de erro; só a área do app, sem a barra nativa.
    /// Erro com a janela minimizada e no `Headless`, que não pinta.
    ///
    /// ```ignore
    /// cx.capture_frame(|_: &mut App, img, cx| {
    ///     if let Ok(img) = img {
    ///         cx.spawn(move || img.save_png("tela.png"), |_: &mut App, r, _| r.unwrap_or_else(|e| eprintln!("{e}")));
    ///     }
    /// });
    /// ```
    pub fn capture_frame<V: 'static>(&mut self, done: impl FnOnce(&mut V, crate::error::Result<crate::gfx::FrameImage>, &mut EventCx) + 'static) {
        self.captures.push(Box::new(move |v, img, cx| {
            if let Some(v) = v.downcast_mut::<V>() {
                done(v, img, cx);
            }
        }));
    }

    /// Cancela um timer ainda pendente (sem efeito se já rodou).
    pub fn cancel_timer(&mut self, id: TimerId) {
        self.cancelled.push(id);
    }

    /// Rola o contêiner `id` para `offset` (preso em `[0, máximo]`).
    pub fn scroll_to(&mut self, id: impl Into<ElementId>, offset: f32) {
        self.scroll_requests.push(ScrollRequest::To(id.into(), offset));
    }

    /// Rola o contêiner `id` nos dois eixos (cada um preso ao seu máximo).
    pub fn scroll_to_xy(&mut self, id: impl Into<ElementId>, offset: crate::geometry::Point) {
        self.scroll_requests.push(ScrollRequest::ToXY(id.into(), offset));
    }

    /// Rola `container` o mínimo para `child` ficar inteiro à vista.
    pub fn scroll_into_view(&mut self, container: impl Into<ElementId>, child: impl Into<ElementId>) {
        self.scroll_requests.push(ScrollRequest::IntoView(container.into(), child.into()));
    }

    /// Roda `work` numa thread do pool e depois `done` na thread da UI com a view.
    /// Para código async, `work` pode fazer `runtime.block_on(fut)`; a lib não tem runtime.
    /// Se a janela fechar antes, o resultado é descartado.
    pub fn spawn<V: 'static, T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut V, T, &mut EventCx) + 'static,
    ) -> TaskId {
        let req = super::task::request(work, done);
        let id = req.id;
        self.tasks.push(req);
        id
    }

    /// Para um resultado que outro código entrega depois (seletor de arquivo do SO, callback,
    /// future de outro runtime): devolve um `Responder` que pode ir para qualquer thread; quando
    /// ele responde, `done` roda na UI com a view. Não ocupa uma thread do pool à espera, como
    /// um `spawn` que só bloqueasse.
    pub fn responder<V: 'static, T: Send + 'static>(&mut self, done: impl FnOnce(&mut V, T, &mut EventCx) + 'static) -> super::Responder<T> {
        let (req, r) = super::responder::responder(done);
        self.tasks.push(req);
        r
    }

    /// Descarta o resultado de uma tarefa (o `work` em andamento termina, mas `done` não roda).
    pub fn cancel_task(&mut self, id: TaskId) {
        self.cancelled_tasks.push(id);
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use crate::gfx::WindowCommand;

    #[test]
    fn window_command_queued() {
        let mut cx = EventCx::default();
        cx.window_command(WindowCommand::Minimize);
        cx.window_command(WindowCommand::Close);
        assert_eq!(cx.window_commands, vec![WindowCommand::Minimize, WindowCommand::Close]);
    }

    #[test]
    fn close_asks_and_quit_does_not() {
        let mut cx = EventCx::default();
        cx.close();
        assert!(!cx.quit, "o veto de on_close decide");
        assert_eq!(cx.window_commands, vec![WindowCommand::Close]);
    }
}
