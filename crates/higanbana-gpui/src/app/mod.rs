//! App: janela + view + laço de eventos "retido leve".
mod events;
mod fonts;
mod measurer;
mod overlay;
mod requests;
mod run;
mod theme_fade;

pub use measurer::GpuMeasurer;

use crate::cx::RenderCx;
use crate::element::Element;
use crate::error::Result;
use crate::gfx::{BackendKind, WindowOptions};
use crate::theme::Theme;

/// Estado da aplicação que sabe se descrever como árvore de elementos.
pub trait View: Sized + 'static {
    fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self>;
}

/// Configuração do app; `run` bloqueia até a janela fechar.
pub struct App {
    pub(crate) backend: BackendKind,
    pub(crate) theme: Theme,
    pub(crate) show_stats: bool,
    pub(crate) vsync: bool,
    /// `Inbox<V>` criado por `mailbox` (tipo apagado até o `run`).
    pub(crate) inbox: Option<Box<dyn std::any::Any>>,
    /// Chamado uma vez com o handle nativo logo depois de a janela abrir.
    pub(crate) on_window: Option<Box<dyn FnOnce(usize)>>,
    /// Pastas com .ttf/.otf somadas ao abrir (`fonts_dir`).
    pub(crate) font_dirs: Vec<std::path::PathBuf>,
    /// `None` = segue a preferência do sistema (`system_reduce_motion`), também ao vivo.
    pub(crate) reduce_motion: Option<bool>,
    /// Par (claro, escuro) que acompanha o tema do sistema (`system_theme`).
    pub(crate) system_theme: Option<(Theme, Theme)>,
    /// Atalhos de `bind`, com o comando de tipo apagado até o `run`.
    pub(crate) keymap_ops: Vec<crate::input::KeymapOp>,
}

impl App {
    pub fn new() -> Self {
        Self { backend: BackendKind::Auto, theme: Theme::dark(), show_stats: false, vsync: true, inbox: None, on_window: None, font_dirs: Vec::new(), reduce_motion: None, system_theme: None, keymap_ops: Vec::new() }
    }

    /// Backend preferido (cai para outro se indisponível).
    pub fn backend(mut self, kind: BackendKind) -> Self {
        self.backend = kind;
        self
    }

    /// Tema fixo (o app não segue o tema do sistema; ver `system_theme`).
    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self.system_theme = None;
        self
    }

    /// Segue o tema claro/escuro do sistema: abre com `light` ou `dark` conforme
    /// `gfx::system_dark()` e, quando o usuário troca no SO, faz um cross-fade de todos os
    /// tokens (`Theme::lerp`, pelo `Animator`: instantâneo com movimento reduzido, sem
    /// quadros em repouso). Sem chamar, o tema é fixo. `cx.set_theme` volta a fixar;
    /// `cx.set_system_theme` volta a seguir.
    pub fn system_theme(mut self, light: Theme, dark: Theme) -> Self {
        self.system_theme = Some((light, dark));
        self
    }

    /// Soma ícones SVG do app aos Lucide embutidos (`icon("nome")`).
    pub fn icons(self, set: crate::icon::IconSet) -> Self {
        crate::icon::register(set);
        self
    }

    /// Pasta com fontes (.ttf/.otf) que o app usa sem instalar no Windows.
    /// Pasta ausente é ignorada; se a família do tema faltar, cai no Segoe UI.
    pub fn fonts_dir(mut self, dir: impl Into<std::path::PathBuf>) -> Self {
        self.font_dirs.push(dir.into());
        self
    }

    /// Caixa de correio para mandar trabalho de outras threads à view `V`
    /// (a mesma passada a `run`). Chamar antes de `run`.
    pub fn mailbox<V: View>(&mut self) -> crate::cx::Mailbox<V> {
        let (tx, rx) = crate::cx::inbox::<V>();
        self.inbox = Some(Box::new(rx));
        tx
    }

    /// `f(handle)` roda uma vez com o handle nativo (HWND) da janela aberta.
    pub fn on_window(mut self, f: impl FnOnce(usize) + 'static) -> Self {
        self.on_window = Some(Box::new(f));
        self
    }

    /// Desenha backend, tempo de frame e memória no canto da janela.
    pub fn show_stats(mut self, on: bool) -> Self {
        self.show_stats = on;
        self
    }

    /// Movimento reduzido fixo: toda animação vai direto ao alvo, `presence` não faz fade e
    /// `animate_loop` fica parado. Sem chamar, o app segue a preferência do sistema
    /// ("Mostrar animações" no Windows, "Reduzir movimento" no macOS), inclusive quando ela
    /// muda com o app aberto. Muda depois com `cx.set_reduce_motion` (que também deixa de
    /// seguir o sistema).
    pub fn reduce_motion(mut self, on: bool) -> Self {
        self.reduce_motion = Some(on);
        self
    }

    /// Atalho da janela: `App::new().bind("cmd-k", |v: &mut MyView, cx| ...)`. `V` é a view
    /// passada a `run` (outro tipo é ignorado). Combinação com ctrl/cmd/alt/meta roda antes dos
    /// handlers dos elementos (um campo focado não a engole); tecla simples (`"f5"`) roda depois
    /// deles e dos padrões (Tab, Escape...), se ninguém tratou. Entra em pânico com texto inválido.
    pub fn bind<V: View>(mut self, keystroke: &str, cmd: impl Fn(&mut V, &mut crate::cx::EventCx) + 'static) -> Self {
        let ks = crate::input::parse_or_panic(keystroke);
        let cmd: crate::input::Command<V> = std::rc::Rc::new(cmd);
        self.keymap_ops.push(crate::input::KeymapOp::Bind(ks, Box::new(cmd)));
        self
    }

    pub fn vsync(mut self, on: bool) -> Self {
        self.vsync = on;
        self
    }

    /// Abre a janela e roda até ela fechar (ou `cx.quit()`).
    pub fn run<V: View>(self, options: WindowOptions, view: V) -> Result<()> {
        run::run(self, options, view)
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}
