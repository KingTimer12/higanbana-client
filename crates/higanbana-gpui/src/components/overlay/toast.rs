//! Toast e a fila `Toasts` guardada na view. Cada toast vence `duration` depois
//! de entrar; o `Toaster` esconde os vencidos e agenda o próximo redesenho no
//! prazo (sem timers nem polling). Vencidos saem da memória no próximo `push`.
//! O prazo congela enquanto o ponteiro está sobre o toast ou o arrasta.
use super::toast_state::{Deadline, DragEnd, DragTracker};
use crate::components::Variant;
use std::borrow::Cow;
use std::time::{Duration, Instant};

/// Identificador de um toast na fila (para `dismiss`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToastId(pub(crate) u64);

/// Notificação curta: título, descrição opcional, variante e duração.
#[derive(Debug, Clone)]
pub struct Toast {
    pub title: Cow<'static, str>,
    pub description: Option<Cow<'static, str>>,
    /// `Destructive` vale como `tone(ToastTone::Error)`; as demais são tratadas como `Default`.
    pub variant: Variant,
    pub duration: Duration,
    /// Tom do aviso: ícone e borda coloridos.
    pub tone: Option<ToastTone>,
}

/// Tom de um aviso: define ícone e cor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastTone {
    Info,
    Success,
    Warning,
    Error,
}

impl ToastTone {
    /// Ícone e cor (kit: info, circle-check, triangle-alert, circle-x). `destructive` é cor de
    /// fundo e pode sumir sobre o cartão (no tema escuro é um vinho): aí vale o vermelho-base.
    pub fn look(self, t: &crate::theme::Theme) -> (&'static str, crate::color::Color) {
        match self {
            ToastTone::Info => ("info", t.info),
            ToastTone::Success => ("circle-check", t.success),
            ToastTone::Warning => ("triangle-alert", t.warning),
            ToastTone::Error if t.destructive.contrast(t.background) < 3.0 => ("circle-x", t.base.red),
            ToastTone::Error => ("circle-x", t.destructive),
        }
    }
}

/// Duração das notificações do kit.
pub const NOTIFICATION_DURATION: Duration = Duration::from_secs(5);

impl Toast {
    pub fn new(title: impl Into<Cow<'static, str>>) -> Self {
        Self { title: title.into(), description: None, variant: Variant::Default, duration: Duration::from_secs(4), tone: None }
    }

    pub fn tone(mut self, t: ToastTone) -> Self {
        self.tone = Some(t);
        self
    }

    pub fn description(mut self, d: impl Into<Cow<'static, str>>) -> Self {
        self.description = Some(d.into());
        self
    }

    pub fn variant(mut self, v: Variant) -> Self {
        self.variant = v;
        self
    }

    /// O tom que vale: o pedido, ou erro para `Variant::Destructive`.
    pub(super) fn effective_tone(&self) -> Option<ToastTone> {
        self.tone.or((self.variant == Variant::Destructive).then_some(ToastTone::Error))
    }

    pub fn duration(mut self, d: Duration) -> Self {
        self.duration = d;
        self
    }
}

pub(super) struct Entry {
    pub id: ToastId,
    pub toast: Toast,
    pub deadline: Deadline,
    /// Dispensado por arraste para este lado (-1.0 / 1.0): sai deslizando.
    pub leaving: Option<f32>,
}

/// Fila de toasts (mais antigo primeiro). Mostra no máximo `max_visible`.
pub struct Toasts {
    pub(super) items: Vec<Entry>,
    next: u64,
    pub(super) max_visible: usize,
    /// Toast sob o ponteiro (prazo congelado).
    hover: Option<ToastId>,
    /// Arraste em curso (prazo congelado).
    drag: Option<(ToastId, DragTracker)>,
}

impl Default for Toasts {
    fn default() -> Self {
        Self { items: Vec::new(), next: 1, max_visible: 3, hover: None, drag: None }
    }
}

impl Toasts {
    pub fn new() -> Self {
        Self::default()
    }

    /// Quantos aparecem ao mesmo tempo (os mais recentes).
    pub fn max_visible(mut self, n: usize) -> Self {
        self.max_visible = n.max(1);
        self
    }

    /// Enfileira um toast agora.
    pub fn push(&mut self, toast: Toast) -> ToastId {
        self.push_at(toast, Instant::now())
    }

    /// Como `push`, com o instante explícito (testes, relógio próprio).
    pub fn push_at(&mut self, toast: Toast, now: Instant) -> ToastId {
        self.prune(now);
        let id = ToastId(self.next);
        self.next += 1;
        let deadline = Deadline::new(now, toast.duration);
        self.items.push(Entry { id, toast, deadline, leaving: None });
        id
    }

    /// Notificação de sucesso no visual do kit (5 s).
    pub fn push_success(&mut self, message: impl Into<Cow<'static, str>>) -> ToastId {
        self.push(Toast::new(message).tone(ToastTone::Success).duration(NOTIFICATION_DURATION))
    }

    /// Notificação de erro no visual do kit (5 s).
    pub fn push_error(&mut self, message: impl Into<Cow<'static, str>>) -> ToastId {
        self.push(Toast::new(message).tone(ToastTone::Error).duration(NOTIFICATION_DURATION))
    }

    /// Fecha um toast (botão "×").
    pub fn dismiss(&mut self, id: ToastId) {
        self.items.retain(|e| e.id != id);
        if self.hover == Some(id) {
            self.hover = None;
        }
        if self.drag.is_some_and(|(d, _)| d == id) {
            self.drag = None;
        }
    }

    /// Esquece os vencidos.
    pub fn prune(&mut self, now: Instant) {
        self.items.retain(|e| e.deadline.alive(now));
    }

    /// Vivos em `now`, mais recente primeiro, limitados a `max_visible`.
    pub(super) fn visible(&self, now: Instant) -> impl Iterator<Item = &Entry> {
        self.items.iter().rev().filter(move |e| e.deadline.alive(now)).take(self.max_visible)
    }

    /// Ids visíveis em `now` (mais recente primeiro).
    pub fn visible_ids(&self, now: Instant) -> Vec<ToastId> {
        self.visible(now).map(|e| e.id).collect()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Próximo vencimento entre os vivos e não pausados (para agendar o redesenho).
    pub(super) fn next_wake(&self, now: Instant) -> Option<Instant> {
        self.items.iter().filter(|e| e.deadline.alive(now)).filter_map(|e| e.deadline.wake_at()).min()
    }

    /// O ponteiro entrou (`on`) ou saiu do toast `id`.
    pub(super) fn set_hover(&mut self, id: ToastId, on: bool, now: Instant, fade: Duration) {
        if on {
            self.hover = Some(id);
        } else if self.hover == Some(id) {
            self.hover = None;
        }
        self.sync_pause(id, now, fade);
    }

    /// Começa a arrastar `id` com o ponteiro em `x`.
    pub(super) fn begin_drag(&mut self, id: ToastId, x: f32, now: Instant, fade: Duration) {
        self.drag = Some((id, DragTracker::new(x, now)));
        self.sync_pause(id, now, fade);
    }

    /// Ponteiro em `x` durante o arraste.
    pub(super) fn drag_to(&mut self, id: ToastId, x: f32, now: Instant) {
        if let Some((_, t)) = self.drag.as_mut().filter(|d| d.0 == id) {
            t.update(x, now);
        }
    }

    /// Deslocamento do arraste em curso de `id`.
    pub(super) fn drag_offset(&self, id: ToastId) -> Option<f32> {
        self.drag.filter(|(d, _)| *d == id).map(|(_, t)| t.dx)
    }

    /// Solta o arraste de `id`: dispensa (sai deslizando por `exit`) ou volta ao lugar.
    pub(super) fn end_drag(&mut self, id: ToastId, now: Instant, fade: Duration, exit: Duration) -> Option<DragEnd> {
        let (_, t) = self.drag.take().filter(|(d, _)| *d == id)?;
        let end = t.end(now);
        match end {
            DragEnd::Dismiss(dir) => {
                if let Some(e) = self.items.iter_mut().find(|e| e.id == id) {
                    e.leaving = Some(dir);
                    e.deadline.expire_in(now, exit);
                }
            }
            DragEnd::SpringBack => self.sync_pause(id, now, fade),
        }
        Some(end)
    }

    /// Congela o prazo de `id` se há hover ou arraste; senão retoma.
    fn sync_pause(&mut self, id: ToastId, now: Instant, fade: Duration) {
        let hold = self.hover == Some(id) || self.drag.is_some_and(|(d, _)| d == id);
        if let Some(e) = self.items.iter_mut().find(|e| e.id == id && e.leaving.is_none()) {
            if hold { e.deadline.pause(now, fade) } else { e.deadline.resume(now) }
        }
    }
}
