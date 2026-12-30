//! Camadas de efeito por shader, para pôr dentro de um elemento `relative()`: granulado
//! ([`grain`]), sombra interna ([`inner_shadow`]), borda luminosa ([`BorderBeam`]) e luz que
//! segue o cursor ([`Spotlight`]).
//!
//! Cada camada cobre o pai, não muda o layout e não reconstrói a view: granulado e sombra são
//! parados, a borda só repinta o próprio retângulo e a luz segue o mouse por um `Signal`. Sem a
//! feature `shaders` (ou se a tradução falhar) a camada fica vazia. São WGSL deste crate.
mod beam;
mod layers;
mod spotlight;
#[cfg(test)]
mod tests;

pub use beam::BorderBeam;
pub use layers::{grain, inner_shadow};
pub use spotlight::{Spotlight, SpotlightState};

use crate::element::{div, Element};
use crate::gfx::{Shader, ShaderParams};
use crate::style::Styled;

/// Camada que cobre o pai com cantos `radius`; `None` = sem shader, sem desenho.
fn layer<V>(shader: Option<Shader>, params: ShaderParams, radius: f32) -> Element<V> {
    let e = div().absolute().inset(0.0).rounded(radius);
    match shader {
        Some(s) => e.shader(&s, params),
        None => e,
    }
}
