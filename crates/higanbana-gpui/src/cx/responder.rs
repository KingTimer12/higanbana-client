//! `Responder`: um resultado que chega depois, de qualquer thread, sem ocupar o pool (que tem
//! poucas threads). Para APIs que já são assíncronas por conta própria: seletor de arquivo do
//! SO, callback de C, future de outro runtime.
use super::event::EventCx;
use super::task::{Output, TaskId, TaskReq, Work};
use crate::gfx::Waker;
use std::any::Any;
use std::marker::PhantomData;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// Resposta e destino se encontram em qualquer ordem: ela pode vir ainda dentro do handler,
/// antes de o app registrar o pedido.
#[derive(Default)]
pub(crate) struct Slot {
    out: Option<Output>,
    sink: Option<(TaskId, Sender<(TaskId, Output)>, Waker)>,
}

impl Slot {
    fn flush(&mut self) {
        if self.sink.is_none() || self.out.is_none() {
            return;
        }
        if let (Some((id, tx, waker)), Some(out)) = (self.sink.take(), self.out.take())
            && tx.send((id, out)).is_ok() {
                waker.wake();
            }
    }

    pub(crate) fn connect(slot: &Mutex<Slot>, id: TaskId, tx: Sender<(TaskId, Output)>, waker: Waker) {
        if let Ok(mut s) = slot.lock() {
            s.sink = Some((id, tx, waker));
            s.flush();
        }
    }
}

/// Metade que responde, criada por `EventCx::responder`. É `Send`: pode ir para outra thread
/// ou para dentro de um callback. Solta sem responder = desistiu (nada roda na view).
pub struct Responder<T> {
    slot: Arc<Mutex<Slot>>,
    _t: PhantomData<fn(T)>,
}

impl<T: Send + 'static> Responder<T> {
    /// Entrega o resultado e acorda o app; o callback roda na thread da UI com a view.
    pub fn send(self, value: T) {
        self.put(Some(value));
    }
}

impl<T> Responder<T> {
    fn put(&self, out: Option<T>)
    where
        T: Send + 'static,
    {
        self.put_raw(Box::new(out));
    }

    fn put_raw(&self, out: Output) {
        if let Ok(mut s) = self.slot.lock() {
            s.out.get_or_insert(out);
            s.flush();
        }
    }
}

impl<T> Drop for Responder<T> {
    fn drop(&mut self) {
        // Libera o callback guardado no app. Depois de um `send` já não há destino: sem efeito.
        self.put_raw(Box::new(()));
    }
}

/// O pedido a registrar no app e a metade que responde.
pub(crate) fn responder<V: 'static, T: Send + 'static>(done: impl FnOnce(&mut V, T, &mut EventCx) + 'static) -> (TaskReq, Responder<T>) {
    let slot = Arc::new(Mutex::new(Slot::default()));
    let req = TaskReq {
        id: TaskId::next(),
        work: Work::External(slot.clone()),
        done: Box::new(move |v: &mut dyn Any, out: Output, cx: &mut EventCx| {
            // Desistência chega como `()`: o downcast falha e `done` cai sem rodar.
            if let (Some(v), Ok(out)) = (v.downcast_mut::<V>(), out.downcast::<Option<T>>())
                && let Some(out) = *out {
                    done(v, out, cx);
                }
        }),
    };
    (req, Responder { slot, _t: PhantomData })
}
