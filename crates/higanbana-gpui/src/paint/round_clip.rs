//! Cantos redondos de um contêiner que recorta (`overflow_hidden`). O recorte do núcleo é um
//! retângulo; então a caixa que cobre um canto do contêiner é cortada nele e ganha o mesmo canto.
//! Texto, ícones e shaders seguem só o recorte retangular.
use crate::geometry::{Corners, Rect};
use crate::gfx::Quad;
use crate::layout::padding_box;
use crate::style::Style;
use crate::tree::node::Node;

/// Diferença (px) que ainda conta como a mesma borda: o layout tem frações.
const SAME_EDGE: f32 = 0.5;

const FULL_UV: Rect = Rect::new(0.0, 0.0, 1.0, 1.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RoundClip {
    rect: Rect,
    radius: Corners<f32>,
}

impl RoundClip {
    /// O que vale para os filhos de `n`, que recorta com `style`; `outer` = o de fora.
    pub fn inside<V>(n: &Node<V>, style: &Style, k: f32, outer: Option<RoundClip>) -> Option<RoundClip> {
        let rect = padding_box(n);
        // Raio de pílula (9999) vira o que cabe na caixa.
        let most = rect.size.width.min(rect.size.height) / 2.0;
        let radius = style.radius.map(|r| (r * k - style.border_width).clamp(0.0, most.max(0.0)));
        if radius == Corners::default() {
            return outer;
        }
        let (rect, radius) = outer.and_then(|o| o.fit(rect, radius)).unwrap_or((rect, radius));
        Some(RoundClip { rect, radius })
    }

    /// `rect` cortado no contêiner, com os cantos dele onde coincidem. `None` = não encosta em
    /// nenhum canto redondo: pinta como está.
    pub fn fit(&self, rect: Rect, own: Corners<f32>) -> Option<(Rect, Corners<f32>)> {
        let (c, x) = (self.rect, rect.intersect(&self.rect));
        if x.is_empty() {
            return None;
        }
        let same = |a: f32, b: f32| (a - b).abs() < SAME_EDGE;
        let (l, t) = (same(x.origin.x, c.origin.x), same(x.origin.y, c.origin.y));
        let (r, b) = (same(x.right(), c.right()), same(x.bottom(), c.bottom()));
        // O canto original de `rect` só continua onde nada foi cortado.
        let (kl, kt) = (same(x.origin.x, rect.origin.x), same(x.origin.y, rect.origin.y));
        let (kr, kb) = (same(x.right(), rect.right()), same(x.bottom(), rect.bottom()));
        let corner = |at: bool, clip: f32, kept: bool, own: f32| (if at { clip } else { 0.0 }).max(if kept { own } else { 0.0 });
        let radius = Corners {
            top_left: corner(l && t, self.radius.top_left, kl && kt, own.top_left),
            top_right: corner(r && t, self.radius.top_right, kr && kt, own.top_right),
            bottom_right: corner(r && b, self.radius.bottom_right, kr && kb, own.bottom_right),
            bottom_left: corner(l && b, self.radius.bottom_left, kl && kb, own.bottom_left),
        };
        let touches = [(l && t, self.radius.top_left), (r && t, self.radius.top_right), (r && b, self.radius.bottom_right), (l && b, self.radius.bottom_left)];
        touches.iter().any(|(at, r)| *at && *r > 0.0).then_some((x, radius))
    }

    /// Caixa: com borda ou sombra só troca os cantos, e só se não for cortada.
    pub fn quad(&self, q: Quad) -> Quad {
        let Some((rect, radius)) = self.fit(q.rect, q.radius) else { return q };
        let plain = q.border_width <= 0.0 && q.shadow.is_transparent();
        let whole = (rect.size.width - q.rect.size.width).abs() < SAME_EDGE && (rect.size.height - q.rect.size.height).abs() < SAME_EDGE;
        match (plain, whole) {
            (true, _) => Quad { rect, radius, ..q },
            (false, true) => Quad { radius, ..q },
            (false, false) => q,
        }
    }

    /// Imagem que mostra a parte `uv` em `rect`.
    pub fn image(&self, rect: Rect, uv: Rect, own: Corners<f32>) -> Option<(Rect, Rect, Corners<f32>)> {
        let (x, radius) = self.fit(rect, own)?;
        Some((x, crop_uv(rect, uv, x), radius))
    }
}

/// Parte de `uv` que cai em `x`, um pedaço de `rect`.
fn crop_uv(rect: Rect, uv: Rect, x: Rect) -> Rect {
    if x == rect {
        return uv;
    }
    let (sx, sy) = (uv.size.width / rect.size.width.max(1e-3), uv.size.height / rect.size.height.max(1e-3));
    Rect::new(uv.origin.x + (x.origin.x - rect.origin.x) * sx, uv.origin.y + (x.origin.y - rect.origin.y) * sy, x.size.width * sx, x.size.height * sy)
}

/// Pinta a imagem inteira em `rect`, respeitando o canto do contêiner.
pub(super) fn whole_image(clip: Option<RoundClip>, rect: Rect, own: Corners<f32>) -> Option<(Rect, Rect, Corners<f32>)> {
    clip?.image(rect, FULL_UV, own)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIP: RoundClip = RoundClip { rect: Rect::new(10.0, 10.0, 80.0, 60.0), radius: Corners { top_left: 20.0, top_right: 20.0, bottom_right: 20.0, bottom_left: 20.0 } };

    #[test]
    fn quem_nao_encosta_num_canto_fica_como_esta() {
        for r in [Rect::new(20.0, 20.0, 10.0, 10.0), Rect::new(10.0, 30.0, 80.0, 10.0), Rect::new(200.0, 0.0, 5.0, 5.0)] {
            assert_eq!(CLIP.fit(r, Corners::all(3.0)), None, "{r:?}");
        }
    }

    #[test]
    fn faixa_no_topo_ganha_so_os_cantos_de_cima() {
        let (r, c) = CLIP.fit(Rect::new(10.0, 10.0, 80.0, 25.0), Corners::all(4.0)).unwrap();
        assert_eq!(r, Rect::new(10.0, 10.0, 80.0, 25.0));
        assert_eq!(c.to_array(), Corners { top_left: 20.0, top_right: 20.0, bottom_right: 4.0, bottom_left: 4.0 }.to_array());
    }

    #[test]
    fn imagem_maior_e_cortada_sem_esticar() {
        // 160 px de largura começando 40 px antes: aparece a metade do meio.
        let (r, uv, c) = CLIP.image(Rect::new(-30.0, 10.0, 160.0, 60.0), FULL_UV, Corners::all(5.0)).unwrap();
        assert_eq!((r, uv, c), (CLIP.rect, Rect::new(0.25, 0.0, 0.5, 1.0), CLIP.radius));
    }

    #[test]
    fn caixa_com_borda_cortada_nao_muda() {
        let q = Quad { rect: Rect::new(0.0, 10.0, 90.0, 60.0), border_width: 1.0, ..Quad::default() };
        assert_eq!(CLIP.quad(q), q);
        let inteira = CLIP.quad(Quad { rect: CLIP.rect, ..q });
        assert_eq!((inteira.rect, inteira.radius), (CLIP.rect, CLIP.radius));
    }
}
