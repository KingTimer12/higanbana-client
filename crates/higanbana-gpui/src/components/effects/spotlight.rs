//! `Spotlight`: luz suave que segue o cursor sobre um card.
use super::layer;
use crate::anim::Transition;
use crate::color::Color;
use crate::components::Component;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, Element, ElementId, PointerEvent};
use crate::geometry::Point;
use crate::gfx::{Shader, ShaderParams};
use crate::live::Signal;
use crate::style::Styled;

thread_local! {
    static SPOT: Option<Shader> = Shader::wgsl(include_str!("spotlight.wgsl")).ok();
}

const FADE: Transition = Transition::ms(180);

/// Posição do cursor. Fica na view (clonar aponta para a mesma posição).
#[derive(Debug, Clone, Default)]
pub struct SpotlightState {
    pub(super) at: Signal<Point>,
}

/// `Spotlight::new("card", &v.luz, conteudo).radius(8.0).render(cx)`: envolve `content` num
/// elemento com este id. Mexer o mouse só repinta a luz; a view não é reconstruída.
pub struct Spotlight<V> {
    id: ElementId,
    state: SpotlightState,
    content: Element<V>,
    color: Option<Color>,
    size: f32,
    radius: f32,
}

pub(super) fn spot_params(color: Color, size: f32, at: Point) -> ShaderParams {
    let mut p: ShaderParams = [[0.0; 4]; 16];
    p[0] = color.into();
    p[1] = [at.x, at.y, size.max(1.0), 0.0];
    p
}

impl<V: 'static> Spotlight<V> {
    pub fn new(id: impl Into<ElementId>, state: &SpotlightState, content: Element<V>) -> Self {
        Spotlight { id: id.into(), state: state.clone(), content, color: None, size: 220.0, radius: 0.0 }
    }

    /// Cor da luz; o alfa é a força (padrão: `foreground` a 10%).
    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }

    /// Raio da luz em px.
    pub fn size(mut self, px: f32) -> Self {
        self.size = px;
        self
    }

    /// Cantos do card.
    pub fn radius(mut self, px: f32) -> Self {
        self.radius = px;
        self
    }
}

impl<V: 'static> Component<V> for Spotlight<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let color = self.color.unwrap_or(cx.theme().foreground.alpha(0.1));
        let (size, at) = (self.size, self.state.at);
        let shader = SPOT.with(Clone::clone);
        let mut light = layer(shader.clone(), spot_params(color, size, at.get()), self.radius);
        if let Some(s) = shader {
            light = light.bind(&at, move |st, p| st.shader(&s, spot_params(color, size, *p)));
        }
        let light = light.id(ElementId(self.id.0.rotate_left(11) ^ 0x73_706f_74)).opacity(0.0).hover(|s| s.opacity(1.0)).hover_group(self.id).hover_transition(FADE);
        div()
            .id(self.id)
            .relative()
            .on_mouse_move_passive(move |_: &mut V, ev: &PointerEvent, _: &mut EventCx| at.set(ev.local))
            .child(self.content)
            .child(light)
    }
}
