//! Acordar o laço da UI a partir de outra thread (quadro de vídeo, rede...).
use higanbana_gpui_sys as sys;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Ponteiro da janela protegido: a janela zera ao morrer, então `wake` vira no-op.
pub(crate) struct WakeTarget {
    win: Mutex<usize>,
    /// `wake` foi chamado: a view tem de ser reconstruída.
    asked: AtomicBool,
}

/// Clonável e enviável entre threads. `wake` faz o app reconstruir a view.
#[derive(Clone)]
pub struct Waker(Option<Arc<WakeTarget>>);

impl Waker {
    pub(crate) fn new(win: *mut sys::hg_window) -> (Self, Arc<WakeTarget>) {
        let t = Arc::new(WakeTarget { win: Mutex::new(win as usize), asked: AtomicBool::new(false) });
        (Waker(Some(t.clone())), t)
    }

    /// Não acorda nada (testes, sem janela).
    pub fn noop() -> Self {
        Waker(None)
    }

    pub fn wake(&self) {
        if let Some(t) = &self.0 {
            t.asked.store(true, Ordering::Release);
        }
        self.wake_queue();
    }

    /// Acorda o laço só para esvaziar as filas (caixa de correio, tarefas): quem decide se a
    /// view muda é a mensagem, com `cx.notify()`.
    pub(crate) fn wake_queue(&self) {
        let Some(t) = &self.0 else { return };
        let guard = t.win.lock().unwrap_or_else(|e| e.into_inner());
        if *guard != 0 {
            // SAFETY: a janela só é destruída depois de zerar o alvo sob este mesmo lock.
            unsafe { sys::hg_window_wake(*guard as *mut sys::hg_window) };
        }
    }
}

impl WakeTarget {
    pub(crate) fn clear(&self) {
        *self.win.lock().unwrap_or_else(|e| e.into_inner()) = 0;
    }

    pub(crate) fn take(&self) -> bool {
        self.asked.swap(false, Ordering::AcqRel)
    }
}

impl std::fmt::Debug for Waker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Waker")
    }
}
