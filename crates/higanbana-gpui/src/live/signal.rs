//! `Signal`: valor observável. Mudar acorda a pintura dos elementos ligados a ele.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

thread_local! {
    /// Algum sinal mudou desde a última pintura.
    static PENDING: Cell<bool> = const { Cell::new(false) };
}

/// Lê e zera o aviso de mudança (laço do app).
pub(crate) fn take_pending() -> bool {
    PENDING.with(|p| p.replace(false))
}

struct Inner<T> {
    value: RefCell<T>,
    version: Cell<u64>,
}

/// Valor guardado na view e ligado a elementos com `Element::bind` ou [`live_text`](super::live_text).
/// `set` não reconstrói a view: não chame `cx.notify()` se só o sinal mudou. Clonar é barato e
/// aponta para o mesmo valor. É da thread da UI; de outra thread, mude-o por uma `Mailbox`.
pub struct Signal<T>(Rc<Inner<T>>);

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Signal(self.0.clone())
    }
}

impl<T: Default> Default for Signal<T> {
    fn default() -> Self {
        Signal::new(T::default())
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Signal").field(&self.0.value.borrow()).finish()
    }
}

impl<T> Signal<T> {
    pub fn new(value: T) -> Self {
        Signal(Rc::new(Inner { value: RefCell::new(value), version: Cell::new(1) }))
    }

    /// Lê sem copiar. Não chame `set`/`update` deste sinal dentro de `f`.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.0.value.borrow())
    }

    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.0.value.borrow().clone()
    }

    /// Troca o valor. Igual ao atual: nada acontece (nenhum quadro).
    pub fn set(&self, value: T)
    where
        T: PartialEq,
    {
        if *self.0.value.borrow() != value {
            *self.0.value.borrow_mut() = value;
            self.changed();
        }
    }

    /// Altera no lugar; sempre conta como mudança.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        f(&mut self.0.value.borrow_mut());
        self.changed();
    }

    /// Cresce a cada mudança.
    pub(crate) fn version(&self) -> u64 {
        self.0.version.get()
    }

    fn changed(&self) {
        self.0.version.set(self.0.version.get() + 1);
        PENDING.with(|p| p.set(true));
    }
}
