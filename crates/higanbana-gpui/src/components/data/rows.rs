//! `Rows`: eixo vertical da `DataGrid`, linhas uniformes com no máximo uma linha extra
//! (`DataGrid::detail`) sob uma delas. Contas diretas, sem somas prefixas (1M de linhas).
use crate::components::list::Axis1D;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rows {
    /// Linhas, com as de esqueleto.
    count: usize,
    pub height: f32,
    /// Linha da tela aberta e a altura da extra.
    open: Option<(usize, f32)>,
}

impl Rows {
    pub fn new(count: usize, height: f32, open: Option<(usize, f32)>) -> Self {
        Rows { count, height, open: open.map(|(r, h)| (r, h.max(0.0))) }
    }

    /// Quanto a linha extra empurra a linha `r`.
    pub fn shift(&self, r: usize) -> f32 {
        self.open.filter(|o| r > o.0).map_or(0.0, |o| o.1)
    }

    /// Topo da linha `r`.
    pub fn top(&self, r: usize) -> f32 {
        r as f32 * self.height + self.shift(r)
    }

    pub fn total(&self) -> f32 {
        self.count as f32 * self.height + self.open.map_or(0.0, |o| o.1)
    }

    /// Topo e altura da linha extra.
    pub fn detail(&self) -> Option<(f32, f32)> {
        self.open.map(|(r, h)| ((r + 1) as f32 * self.height, h))
    }

    /// `y` sem a linha extra (dentro dela, o topo dela).
    fn flat(&self, y: f32) -> f32 {
        match self.detail() {
            Some((top, h)) if y > top => (y - h).max(top),
            _ => y,
        }
    }

    /// Linha em `y`; `None` acima da primeira, na linha extra e depois da última.
    pub fn at(&self, y: f32) -> Option<usize> {
        if y < 0.0 || self.detail().is_some_and(|(top, h)| y >= top && y < top + h) {
            return None;
        }
        Some((self.flat(y) / self.height) as usize).filter(|&r| r < self.count)
    }

    /// Linhas que cruzam a vista, com `overscan` vistas de folga de cada lado.
    pub fn visible(&self, offset: f32, view: f32, overscan: f32) -> Range<usize> {
        let lo = self.flat(offset - overscan * view);
        let hi = self.flat(offset + (1.0 + overscan) * view);
        let axis = Axis1D::uniform(self.count, self.height, 0.0);
        if axis.index_at(lo) >= self.count {
            return self.count..self.count;
        }
        let r = axis.visible_range(lo, hi - lo, 0.0);
        r.start..r.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sem_linha_extra_e_uniforme() {
        let r = Rows::new(10, 20.0, None);
        assert_eq!((r.top(3), r.total(), r.at(59.9), r.at(60.0)), (60.0, 200.0, Some(2), Some(3)));
        assert_eq!((r.at(-1.0), r.at(200.0)), (None, None));
        assert_eq!(r.visible(40.0, 40.0, 0.0), 2..4);
    }

    #[test]
    fn a_linha_extra_empurra_as_seguintes() {
        let r = Rows::new(10, 20.0, Some((2, 100.0)));
        assert_eq!((r.top(2), r.top(3), r.total()), (40.0, 160.0, 300.0));
        assert_eq!(r.detail(), Some((60.0, 100.0)));
        assert_eq!([r.at(59.0), r.at(60.0), r.at(159.0), r.at(160.0)], [Some(2), None, None, Some(3)]);
        assert_eq!(r.visible(0.0, 100.0, 0.0), 0..3, "o resto da vista é da extra");
        assert_eq!(r.visible(150.0, 40.0, 0.0), 3..5);
        for i in 0..10 {
            assert_eq!(r.at(r.top(i)), Some(i));
        }
    }

    #[test]
    fn extra_na_ultima_linha() {
        let r = Rows::new(3, 20.0, Some((2, 500.0)));
        assert_eq!(r.visible(200.0, 100.0, 0.0), 3..3, "só a extra à vista");
        assert_eq!(r.total(), 560.0);
    }
}
