//! Serviços do app que os contextos consultam sob demanda: medidor de texto e área de
//! transferência.
//! O laço instala um conjunto na thread da UI ao abrir a janela; os testes instalam
//! falsos (`FakeMeasurer`). Nada é copiado para cada `EventCx`/`RenderCx`: criar um
//! contexto continua de graça e só quem chama `measure_text`/`clipboard_*` paga a consulta.
use crate::geometry::Size;
use crate::gfx::FontSpec;
use crate::layout::TextMeasurer;
use crate::style::TextStyle;
use crate::text_input::{Clipboard, ClipboardItem, SystemClipboard};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// O que o app oferece aos contextos.
pub(crate) struct Services {
    /// Medidor do frame (o mesmo do layout; passa pelo cache de texto moldado do core).
    pub measurer: RefCell<Box<dyn TextMeasurer>>,
    /// Família padrão de `measure_text` no `EventCx` (a do tema atual).
    pub family: Cell<&'static str>,
    /// Área de transferência (a do sistema; testes trocam por uma em memória).
    pub clipboard: RefCell<Box<dyn Clipboard>>,
    /// Janela do app (`cx.window_placement()`); nula fora do laço e depois de fechar.
    pub window: Cell<*mut higanbana_gpui_sys::hg_window>,
}

impl Services {
    pub fn new(measurer: impl TextMeasurer + 'static, family: &'static str) -> Self {
        Self { measurer: RefCell::new(Box::new(measurer)), family: Cell::new(family), clipboard: RefCell::new(Box::new(SystemClipboard)), window: Cell::new(std::ptr::null_mut()) }
    }

    /// Troca a área de transferência (testes).
    pub fn with_clipboard(mut self, c: impl Clipboard + 'static) -> Self {
        self.clipboard = RefCell::new(Box::new(c));
        self
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Rc<Services>>> = const { RefCell::new(None) };
}

/// Mantém `Services` instalados nesta thread; ao cair, volta o conjunto anterior.
pub(crate) struct Installed(Option<Rc<Services>>);

/// Instala `s` como serviços da thread atual até o guarda cair.
pub(crate) fn install(s: Rc<Services>) -> Installed {
    Installed(CURRENT.with(|c| c.replace(Some(s))))
}

impl Drop for Installed {
    fn drop(&mut self) {
        let prev = self.0.take();
        CURRENT.with(|c| *c.borrow_mut() = prev);
    }
}

/// Roda `f` com os serviços instalados (`None` fora do app e em testes sem falso).
pub(crate) fn with<R>(f: impl FnOnce(Option<&Services>) -> R) -> R {
    CURRENT.with(|c| f(c.borrow().as_deref()))
}

/// Tamanho de `text` numa linha (sem quebra) em `size` px lógicos, peso 400, na família
/// dada ou na padrão. Sem medidor instalado devolve zero.
pub(crate) fn measure_text(text: &str, size: f32, family: Option<&str>) -> Size {
    with(|s| {
        let Some(s) = s else { return Size::default() };
        let family = family.unwrap_or_else(|| s.family.get());
        let style = TextStyle { font: FontSpec::new(family, 400, false), size, wrap: false, ..TextStyle::default() };
        // Um handler que mede dentro de outra medição (não acontece no laço) leva zero
        // em vez de pânico.
        s.measurer.try_borrow_mut().map_or(Size::default(), |mut m| m.measure(text, &style, None))
    })
}

/// Roda `f` com a área de transferência dos serviços (a do sistema se não houver).
pub(crate) fn with_clipboard<R>(f: impl FnOnce(&mut dyn Clipboard) -> R) -> R {
    with(|s| match s.and_then(|s| s.clipboard.try_borrow_mut().ok()) {
        Some(mut c) => f(&mut **c),
        None => f(&mut SystemClipboard),
    })
}

/// A área de transferência dos serviços, para as teclas dos campos de texto (o `Headless` põe a
/// dele, na memória).
pub(crate) struct AppClipboard;

impl Clipboard for AppClipboard {
    fn set_text(&mut self, text: &str) {
        with_clipboard(|c| c.set_text(text));
    }

    fn get_text(&mut self) -> Option<String> {
        with_clipboard(|c| c.get_text())
    }

    fn write(&mut self, item: &ClipboardItem) {
        with_clipboard(|c| c.write(item));
    }

    fn read(&mut self) -> Option<ClipboardItem> {
        with_clipboard(|c| c.read())
    }
}

/// Posição da janela do app (`None` fora do laço).
pub(crate) fn window_placement() -> Option<crate::gfx::WindowPlacement> {
    with(|s| {
        let raw = s?.window.get();
        // SAFETY: o laço só guarda a janela enquanto ela vive (zera antes do drop).
        (!raw.is_null()).then(|| unsafe { crate::gfx::window::placement_of(raw) }).flatten()
    })
}
