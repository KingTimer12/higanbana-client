//! `Axis1D`: itens enfileirados num eixo (linhas de uma lista, colunas de uma grade).
//! Responde `offset(i)`, `index_at(pos)` e a faixa visível em O(1) (tamanho uniforme) ou
//! O(log n) (somas prefixas com busca binária). Montar o eixo variável custa O(n) uma vez;
//! guarde-o (é barato de clonar, `Arc`) em vez de remontar a cada frame.
use super::Range;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub enum Axis1D {
    /// `count` itens de `size`, separados por `gap`.
    Uniform { count: usize, size: f32, gap: f32 },
    /// `starts[i]` = início do item `i`; `starts[n]` = fim do último + `gap`.
    /// Tem `n + 1` entradas e é crescente.
    Variable { starts: Arc<[f32]>, gap: f32 },
}

impl Default for Axis1D {
    fn default() -> Self {
        Axis1D::Uniform { count: 0, size: 0.0, gap: 0.0 }
    }
}

impl Axis1D {
    /// Itens de tamanho fixo (O(1), sem alocação).
    pub fn uniform(count: usize, size: f32, gap: f32) -> Self {
        Axis1D::Uniform { count, size: size.max(0.0), gap: gap.max(0.0) }
    }

    /// Tamanhos variáveis: calcula as somas prefixas (O(n), uma vez).
    pub fn from_sizes(sizes: &[f32], gap: f32) -> Self {
        let gap = gap.max(0.0);
        let mut starts = Vec::with_capacity(sizes.len() + 1);
        let mut y = 0.0f32;
        starts.push(0.0);
        for s in sizes {
            y += s.max(0.0) + gap;
            starts.push(y);
        }
        Axis1D::Variable { starts: starts.into(), gap }
    }

    /// Número de itens.
    pub fn len(&self) -> usize {
        match self {
            Axis1D::Uniform { count, .. } => *count,
            Axis1D::Variable { starts, .. } => starts.len().saturating_sub(1),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn gap(&self) -> f32 {
        match self {
            Axis1D::Uniform { gap, .. } | Axis1D::Variable { gap, .. } => *gap,
        }
    }

    /// Início do item `i` (preso ao fim: `offset(len)` = fim do último + `gap`).
    pub fn offset(&self, i: usize) -> f32 {
        let i = i.min(self.len());
        match self {
            Axis1D::Uniform { size, gap, .. } => i as f32 * (size + gap),
            Axis1D::Variable { starts, .. } => starts[i],
        }
    }

    /// Tamanho do item `i` (0 fora da faixa).
    pub fn size(&self, i: usize) -> f32 {
        if i >= self.len() {
            return 0.0;
        }
        match self {
            Axis1D::Uniform { size, .. } => *size,
            Axis1D::Variable { starts, gap } => starts[i + 1] - starts[i] - gap,
        }
    }

    /// Comprimento de tudo (itens + espaços entre eles).
    pub fn total(&self) -> f32 {
        let n = self.len();
        if n == 0 {
            return 0.0;
        }
        self.offset(n) - self.gap()
    }

    /// Primeiro item cujo fim passa de `pos` (o item sob `pos`, ou o seguinte se `pos` cai
    /// num espaço). `len()` se `pos` está depois de tudo.
    pub fn index_at(&self, pos: f32) -> usize {
        let n = self.len();
        match self {
            Axis1D::Uniform { size, gap, .. } => {
                let stride = size + gap;
                if stride <= 0.0 {
                    return if pos < 0.0 { 0 } else { n };
                }
                // fim(i) = i·stride + size > pos  ⇔  i > (pos − size) / stride
                let k = ((pos - size) / stride).floor() + 1.0;
                if k <= 0.0 { 0 } else { (k as usize).min(n) }
            }
            Axis1D::Variable { starts, gap } => starts[1..].partition_point(|&s| s - gap <= pos),
        }
    }

    /// Primeiro item que começa em `pos` ou depois (fim exclusivo de uma faixa).
    fn first_starting_at(&self, pos: f32) -> usize {
        let n = self.len();
        match self {
            Axis1D::Uniform { size, gap, .. } => {
                let stride = size + gap;
                if pos <= 0.0 {
                    return 0;
                }
                if stride <= 0.0 {
                    return n;
                }
                let k = (pos / stride).ceil();
                (k as usize).min(n)
            }
            Axis1D::Variable { starts, .. } => starts[..n].partition_point(|&s| s < pos),
        }
    }

    /// Itens que cruzam `[offset − overscan·view, offset + (1 + overscan)·view)`.
    pub fn visible_range(&self, offset: f32, view: f32, overscan: f32) -> Range {
        let total = self.total();
        let (lo, hi) = (offset - overscan * view, offset + (1.0 + overscan) * view);
        let start = self.index_at(lo);
        if start >= self.len() {
            return Range { start: 0, end: 0, top: 0.0, total };
        }
        let end = self.first_starting_at(hi).max(start);
        Range { start, end, top: self.offset(start), total }
    }
}
