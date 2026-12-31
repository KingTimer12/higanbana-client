//! Toaster: coloque uma vez na raiz. Empilha os toasts no canto inferior
//! direito, entra deslizando com fade, sai com fade antes de vencer.
//! Pilha física: o `y` de cada toast segue uma mola quando outros entram, saem
//! ou o reordenam; arrastar na horizontal dispensa (por distância ou velocidade)
//! ou volta elástico; o prazo congela no hover e durante o arraste. Com
//! `reduce_motion` tudo vai direto ao alvo. Em repouso não há quadros.
use crate::components::basic::Component;
use super::common::{close_button, nothing, panel, sub, sub_i, Lens, PRESENCE};
use super::toast::{Entry, Toasts};
use super::toast_state::{drag_opacity, stack_offset, stack_stride};
use crate::anim::Transition;
use crate::cx::RenderCx;
use crate::element::{div, overlay, text, Anchor, Element, ElementId};
use crate::icon::icon;
use crate::style::Styled;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Mola do `y` da pilha (reordenar) e do retorno elástico do arraste.
const STACK_SPRING: Transition = Transition::spring(260.0, 26.0);
const RETURN_SPRING: Transition = Transition::spring(320.0, 20.0);
/// Quanto o toast dispensado desliza para fora (px).
const EXIT_TRAVEL: f32 = 420.0;
/// Duração da saída de um toast dispensado por arraste.
const DRAG_EXIT: Duration = Duration::from_millis(180);
/// Altura da primeira linha: o ícone do tom fica centralizado no título.
const TITLE_LINE: f32 = 20.0;

/// Pinta a fila `Toasts` da view; o "×" usa a lente para fechar.
pub struct Toaster<'a, V> {
    id: ElementId,
    toasts: &'a Toasts,
    lens: Lens<V, Toasts>,
}

impl<'a, V: 'static> Toaster<'a, V> {
    pub fn new(id: impl Into<ElementId>, toasts: &'a Toasts, lens: impl Fn(&mut V) -> &mut Toasts + 'static) -> Self {
        Self { id: id.into(), toasts, lens: Rc::new(lens) }
    }

    fn build(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let now = cx.now();
        if let Some(next) = self.toasts.next_wake(now) {
            // Acorda no próximo vencimento (ou no início do fade de saída).
            let fade = PRESENCE.duration;
            let left = next - now;
            cx.request_redraw_in(if left > fade { left - fade } else { left });
        }
        let entries: Vec<&Entry> = self.toasts.visible(now).collect();
        if entries.is_empty() {
            return nothing();
        }
        let mut stack = div().id(self.id).flex_col_reverse().gap(8.0).w(356.0);
        for (slot, e) in entries.into_iter().enumerate() {
            stack = stack.child(self.toast(e, slot, cx));
        }
        overlay(Anchor::window(1.0, 1.0), stack).gap(16.0).into()
    }

    fn toast(&self, e: &Entry, slot: usize, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let key = sub_i(self.id, "toast", e.id.0 as usize);
        let enter = cx.animate_from(key, 0.0, 1.0, PRESENCE);
        let fade = PRESENCE.duration;
        let now = cx.now();
        // Congelado (hover/arraste) não desvanece; senão fade nos últimos `fade`.
        let exit = e.deadline.remaining(now).map_or(1.0, |r| (r.as_secs_f32() / fade.as_secs_f32()).min(1.0));
        let t = enter.min(exit);
        if exit < 1.0 {
            cx.request_animation_frame();
        }
        // y: a posição na pilha (slot) segue uma mola; o layout já pôs o toast no destino,
        // o deslocamento parte da posição antiga e vai a zero.
        let stride = stack_stride(cx.bounds(key).map(|r| r.size.height));
        let anim_slot = cx.animate(sub(key, "slot"), slot as f32, STACK_SPRING);
        let y = stack_offset(slot as f32, anim_slot, stride);
        // x: arrastando segue o ponteiro; solto volta elástico (ou sai, se dispensado).
        let dragging = self.toasts.drag_offset(e.id);
        let target_x = match (dragging, e.leaving) {
            (Some(dx), _) => dx,
            (None, Some(dir)) => dir * EXIT_TRAVEL,
            (None, None) => 0.0,
        };
        let spring = if e.leaving.is_some() { STACK_SPRING } else { RETURN_SPRING };
        let tween = if dragging.is_some() { Transition::ms(1) } else { spring };
        let animated_x = cx.animate(sub(key, "x"), target_x, tween);
        let x = dragging.unwrap_or(animated_x);
        let alpha = t * drag_opacity(x);
        let theme = cx.theme();
        let tone = e.toast.effective_tone().map(|t| t.look(theme));
        let (lens, id) = (self.lens.clone(), e.id);
        let close = close_button(sub(key, "fechar"), theme, cx.focus().visible).on_click(move |v: &mut V, _, cx| {
            lens(v).dismiss(id);
            cx.notify();
        });
        let mut body = div().flex_col().gap(4.0).flex_1().child(text(e.toast.title.clone()).font_weight(600));
        if let Some(d) = &e.toast.description {
            body = body.child(text(d.clone()).opacity(0.9).text_color(theme.muted_foreground));
        }
        let (down, mv, up, hover) = (self.lens.clone(), self.lens.clone(), self.lens.clone(), self.lens.clone());
        let mut card = panel(theme)
            .bg(theme.background)
            .id(key)
            .track_bounds()
            .flex_row()
            .items_start()
            .gap(12.0)
            .p(16.0)
            .translate(x + 24.0 * (1.0 - enter), y)
            .opacity(alpha)
            .on_mouse_down(move |v: &mut V, ev, cx| {
                down(v).begin_drag(id, ev.position.x, Instant::now(), PRESENCE.duration);
                cx.notify();
            })
            .on_mouse_move(move |v: &mut V, ev, cx| {
                if ev.pressed {
                    mv(v).drag_to(id, ev.position.x, Instant::now());
                    cx.notify();
                }
            })
            .on_mouse_up(move |v: &mut V, _, cx| {
                up(v).end_drag(id, Instant::now(), PRESENCE.duration, DRAG_EXIT);
                cx.notify();
            })
            .on_hover(move |v: &mut V, on, cx| {
                hover(v).set_hover(id, on, Instant::now(), PRESENCE.duration);
                cx.notify();
            });
        if let Some((name, color)) = tone {
            let mark = div().flex_shrink_0().h(TITLE_LINE).items_center().child(icon(name).size(16.0).text_color(color));
            card = card.border_color(color.alpha(0.5)).child(mark);
        }
        card.child(body).child(close)
    }
}

impl<V: 'static> Component<V> for Toaster<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        self.build(cx)
    }
}
