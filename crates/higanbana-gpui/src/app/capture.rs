//! `cx.capture_frame`: espera a tela assentar, lê os pixels e entrega ao app.
use crate::cx::{CaptureFn, EventCx};
use crate::error::Result;
use crate::gfx::FrameImage;

/// Quadros seguidos que se sujam sozinhos (`cx.notify()` a cada `cx.defer`) antes de capturar
/// assim mesmo.
const MAX_WAIT: u8 = 8;

/// Pedidos à espera do próximo quadro.
#[derive(Default)]
pub(crate) struct Captures {
    waiting: Vec<CaptureFn>,
    waited: u8,
}

impl Captures {
    pub fn absorb(&mut self, cx: &mut EventCx) -> bool {
        self.waiting.append(&mut cx.captures);
        !self.waiting.is_empty()
    }

    /// O quadro que vai sair agora deve ser lido? `settled` = nada pediu outro logo depois dele.
    pub fn due(&mut self, settled: bool) -> bool {
        if self.waiting.is_empty() {
            return false;
        }
        self.waited += 1;
        settled || self.waited > MAX_WAIT
    }

    /// Entrega o quadro a todos os pedidos.
    pub fn deliver<V: 'static>(&mut self, view: &mut V, image: &Result<FrameImage>) -> EventCx {
        self.waited = 0;
        let mut cx = EventCx::default();
        for f in std::mem::take(&mut self.waiting) {
            f(view, image.clone(), &mut cx);
        }
        cx
    }
}
