//! Componentes do grupo `basic`: Button, Badge, Card, Callout, Separator, Skeleton, Avatar.
//!
//! # Padrão dos componentes
//!
//! Todo componente é um *builder* de dados puro (`Button::new(..).variant(..)`) que
//! só vira [`Element`] em [`Component::render`], recebendo o `RenderCx`. Assim ele lê
//! os tokens do tema, o estado de foco (anel só com foco de teclado) e pode animar,
//! sem guardar referência ao contexto. Uso:
//!
//! ```ignore
//! use higanbana_gpui::components::*;
//! let ok = Button::new("salvar", "Salvar").on_click(|v: &mut App, _, cx| cx.notify()).render(cx);
//! div().child(ok)
//! ```
//!
//! Regras seguidas aqui (e esperadas dos grupos `form`/`overlay`):
//! - um arquivo por componente, cores por variante em funções puras testáveis;
//! - componentes interativos exigem um `id` (foco e animação sobrevivem às reconstruções);
//! - cores sempre do `Theme`, raio de `theme.radius`, alturas de `ComponentSize::height`;
//! - anel de foco só quando `cx.focus().visible` (foco veio do teclado);
//! - desabilitado = opacidade 0.5 + `.disabled(true)` (sem clique, foco nem hover).
mod avatar;
mod badge;
mod button;
mod callout;
mod card;
mod empty_state;
mod glow;
mod icon_button;
mod kbd;
mod link;
mod progress;
mod run_timer;
mod selectable_text;
mod separator;
mod skeleton;
mod spinner;
mod tag;
mod variant_style;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_empty_state;
#[cfg(test)]
mod tests_icon_button;
#[cfg(test)]
mod tests_layout;
#[cfg(test)]
mod tests_progress;
#[cfg(test)]
mod tests_run_timer;
#[cfg(test)]
mod tests_selectable_text;

pub use avatar::{initials, Avatar};
pub use badge::Badge;
pub use button::Button;
pub use callout::{Callout, CalloutColors, CalloutKind};
pub use card::{Card, CardHeader};
pub use empty_state::{card_lift, entry_transition, EmptyState, Welcome, WelcomeCard, STAGGER_MS};
pub use glow::{aura_color, glow_mode, glow_params, GlowMode, GLOW_PERIOD};
pub use icon_button::{icon_button_colors, icon_button_metrics, IconButton};
pub use kbd::Kbd;
pub use link::Link;
pub use progress::{indeterminate_span, Progress, ProgressSize, INDETERMINATE_WIDTH};
pub use run_timer::{format_elapsed, RunTimer, RunTimerState, RUN_TIMER_TICK};
pub use selectable_text::SelectableText;
pub use separator::{Orientation, Separator};
pub use skeleton::{motion_for, shimmer_params, Skeleton, SkeletonMotion, PULSE_MS, SHIMMER_PERIOD};
pub use spinner::Spinner;
pub use tag::Tag;
pub use variant_style::{variant_colors, VariantColors};

use crate::color::Color;
use crate::cx::RenderCx;
use crate::element::Element;
use crate::style::{Style, Styled};

/// Algo que vira um [`Element`] na hora do render, com acesso ao tema/foco/animações.
pub trait Component<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V>;
}

/// Troca de cor dos botões no hover (`transition-colors`, 150 ms): só pintura.
pub(crate) const HOVER_FADE: crate::anim::Transition = crate::anim::Transition::ms(150);

/// Anel de foco do shadcn (`ring-[3px] ring-ring/50 border-ring`) como sombra + borda.
pub fn focus_ring(s: Style, ring: Color) -> Style {
    s.shadow(ring.alpha(0.5), 3.0).border_color(ring)
}
