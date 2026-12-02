//! Serviços do app que os contextos consultam sob demanda (hoje: o medidor de texto).
//! O laço instala um conjunto na thread da UI ao abrir a janela; os testes instalam
//! falsos (`FakeMeasurer`). Nada é copiado para cada `EventCx`/`RenderCx`: criar um
//! contexto continua de graça e só quem chama `measure_text` paga a consulta.
use crate::geometry::Size;
use crate::gfx::FontSpec;
use crate::layout::TextMeasurer;
use crate::style::TextStyle;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// O que o app oferece aos contextos.
pub(crate) struct Services {
    /// Medidor do frame (o mesmo do layout; passa pelo cache de texto moldado do core).
    pub measurer: RefCell<Box<dyn TextMeasurer>>,
    /// Família padrão de `measure_text` no `EventCx` (a do tema atual).
    pub family: Cell<&'static str>,
}

impl Services {
    pub fn new(measurer: impl TextMeasurer + 'static, family: &'static str) -> Self {
        Self { measurer: RefCell::new(Box::new(measurer)), family: Cell::new(family) }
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
