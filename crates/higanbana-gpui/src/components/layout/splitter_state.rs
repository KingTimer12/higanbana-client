//! Lógica pura do `Splitter`: distribuição de tamanhos, arraste e recolher/restaurar.
//! Nada aqui depende da árvore de elementos; tudo é testável com números.

/// Tamanho guardado de um painel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PanelSize {
    /// Pixels lógicos fixos (num painel `flex`, vale como peso na divisão da sobra).
    Px(f32),
    /// Fração `0..1` do espaço total; acompanha o redimensionamento da janela.
    Fraction(f32),
}

impl PanelSize {
    fn resolve(self, total: f32) -> f32 {
        match self {
            PanelSize::Px(v) => v,
            PanelSize::Fraction(f) => f * total,
        }
        .max(0.0)
    }
}

/// Restrições de um painel (a parte sem elemento do `Panel`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelSpec {
    /// Tamanho inicial (antes de qualquer arraste).
    pub size: PanelSize,
    pub min: f32,
    pub max: f32,
    /// Absorve a sobra/falta quando o espaço total muda.
    pub flex: bool,
    /// Duplo clique na alça (ou `SplitterState::toggle`) recolhe para 0.
    pub collapsible: bool,
}

impl Default for PanelSpec {
    fn default() -> Self {
        Self { size: PanelSize::Fraction(0.5), min: 0.0, max: f32::INFINITY, flex: false, collapsible: false }
    }
}

/// Arraste em curso: alça, posição do ponteiro no início e tamanhos em px naquele momento.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub handle: usize,
    pub origin: f32,
    pub start: Vec<f32>,
}

/// Estado do `Splitter`, guardado na view. Os vetores crescem sozinhos para o número
/// de painéis na primeira chamada que recebe as `PanelSpec`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SplitterState {
    pub sizes: Vec<PanelSize>,
    pub collapsed: Vec<bool>,
    pub drag: Option<Drag>,
}

/// Distribui `total` px entre os painéis.
///
/// - Cada painel parte do seu tamanho guardado, preso a `[min, max]`.
/// - `open[i]` (0..1) escala tamanho, mínimo e máximo: 0 = recolhido, 1 = aberto. Valores
///   intermediários são a animação de recolher/restaurar.
/// - A sobra (ou falta) vai para os painéis `flex` abertos, proporcional ao tamanho
///   guardado deles e respeitando os limites. Sem nenhum `flex`, todos os abertos dividem.
/// - Se mesmo assim faltar espaço, os painéis fixos encolhem até o mínimo, do último
///   para o primeiro.
pub fn layout(total: f32, panels: &[PanelSpec], sizes: &[PanelSize], open: &[f32]) -> Vec<f32> {
    let total = total.max(0.0);
    let n = panels.len();
    let o = |i: usize| open.get(i).copied().unwrap_or(1.0).max(0.0);
    let lo = |i: usize| panels[i].min * o(i);
    let hi = |i: usize| (panels[i].max * o(i)).max(lo(i));
    let mut out: Vec<f32> = (0..n)
        .map(|i| {
            let s = sizes.get(i).copied().unwrap_or(panels[i].size).resolve(total);
            (s.clamp(panels[i].min, panels[i].max.max(panels[i].min)) * o(i)).clamp(lo(i), hi(i))
        })
        .collect();
    let any_flex = (0..n).any(|i| panels[i].flex && o(i) > 0.0);
    let is_flex = |i: usize| o(i) > 0.0 && (panels[i].flex || !any_flex);
    let fixed: f32 = (0..n).filter(|&i| !is_flex(i)).map(|i| out[i]).sum();
    distribute(&mut out, total - fixed, &(0..n).filter(|&i| is_flex(i)).collect::<Vec<_>>(), lo, hi);
    // Falta espaço mesmo com os flex no mínimo: encolhe os fixos.
    let mut excess = out.iter().sum::<f32>() - total;
    for i in (0..n).rev() {
        if excess <= 0.0 {
            break;
        }
        if is_flex(i) {
            continue;
        }
        let cut = (out[i] - lo(i)).min(excess).max(0.0);
        out[i] -= cut;
        excess -= cut;
    }
    out
}

/// Reparte `amount` entre `idx` proporcional ao valor atual de cada um (peso), presos
/// a `[lo, hi]`. Quem bate no limite congela e o resto é repartido de novo.
fn distribute(out: &mut [f32], mut amount: f32, idx: &[usize], lo: impl Fn(usize) -> f32, hi: impl Fn(usize) -> f32) {
    let weights: Vec<f32> = idx.iter().map(|&i| out[i]).collect();
    let mut free: Vec<usize> = (0..idx.len()).collect();
    while !free.is_empty() {
        let wsum: f32 = free.iter().map(|&k| weights[k]).sum();
        let (amt, len) = (amount, free.len() as f32);
        let share = |k: usize| if wsum > 0.0 { amt * weights[k] / wsum } else { amt / len };
        let mut frozen = Vec::new();
        for &k in &free {
            let i = idx[k];
            let v = share(k);
            if v < lo(i) || v > hi(i) {
                frozen.push(k);
            }
        }
        if frozen.is_empty() {
            for &k in &free {
                out[idx[k]] = share(k);
            }
            return;
        }
        for &k in &frozen {
            let i = idx[k];
            out[i] = share(k).clamp(lo(i), hi(i));
            amount -= out[i];
        }
        free.retain(|k| !frozen.contains(k));
    }
}

/// Move a alça `handle` (entre os painéis `handle` e `handle + 1`) em `delta` px a partir
/// de `sizes`. O deslocamento é preso pelos limites dos dois vizinhos; painéis
/// recolhidos (tamanho 0 com `collapsed`) não se movem. A soma total não muda.
pub fn drag(sizes: &[f32], panels: &[PanelSpec], collapsed: &[bool], handle: usize, delta: f32) -> Vec<f32> {
    let mut out = sizes.to_vec();
    let (a, b) = (handle, handle + 1);
    if b >= sizes.len() || collapsed.get(a) == Some(&true) || collapsed.get(b) == Some(&true) {
        return out;
    }
    let (pa, pb) = (&panels[a], &panels[b]);
    let lo = (pa.min - sizes[a]).max(sizes[b] - pb.max);
    let hi = (pa.max - sizes[a]).min(sizes[b] - pb.min);
    let d = if lo > hi { 0.0 } else { delta.clamp(lo, hi) };
    out[a] += d;
    out[b] -= d;
    out
}

/// Tamanhos em px (como chegam em `on_resize`/`on_resize_end`) como frações `0..1` da soma,
/// prontas para guardar em `PanelSize::Fraction`. Soma zero devolve zeros.
pub fn split_fractions(sizes: &[f32]) -> Vec<f32> {
    let sum: f32 = sizes.iter().sum();
    sizes.iter().map(|s| if sum > 0.0 { s / sum } else { 0.0 }).collect()
}

impl SplitterState {
    /// Estado com tamanhos iniciais explícitos (senão vale `PanelSpec::size`).
    ///
    /// É o jeito de restaurar larguras salvas: monte o estado uma vez, ao criar a view, e
    /// deixe o `.size(..)` dos painéis só como padrão. Os painéis além de `sizes` usam a
    /// própria spec, e `min`/`max` continuam valendo.
    ///
    /// ```ignore
    /// split: SplitterState::with_sizes(vec![PanelSize::Px(cfg.sidebar)]),
    /// // ao desenhar, grava só no fim do arraste:
    /// .on_resize_end(|v, px, _| v.save_sidebar(px[0]))
    /// ```
    ///
    /// Um painel recolhido chega nos callbacks com 0; o tamanho a que ele volta continua em
    /// `sizes`, e recolhido ou não em `collapsed` (os dois campos são públicos).
    pub fn with_sizes(sizes: Vec<PanelSize>) -> Self {
        Self { sizes, ..Self::default() }
    }

    /// Completa `sizes`/`collapsed` até `panels.len()` com os valores das specs.
    pub fn ensure(&mut self, panels: &[PanelSpec]) {
        let n = panels.len();
        while self.sizes.len() < n {
            self.sizes.push(panels[self.sizes.len()].size);
        }
        self.collapsed.resize(n.max(self.collapsed.len()), false);
    }

    pub fn is_collapsed(&self, i: usize) -> bool {
        self.collapsed.get(i).copied().unwrap_or(false)
    }

    /// Abertura alvo de cada painel (0 recolhido, 1 aberto).
    pub fn open(&self, n: usize) -> Vec<f32> {
        (0..n).map(|i| if self.is_collapsed(i) { 0.0 } else { 1.0 }).collect()
    }

    /// Tamanhos em px, sem animação.
    pub fn layout(&self, total: f32, panels: &[PanelSpec]) -> Vec<f32> {
        layout(total, panels, &self.sizes, &self.open(panels.len()))
    }

    /// Recolhe ou restaura o painel `i` (só se `collapsible`). O tamanho guardado fica
    /// intacto, então restaurar volta ao tamanho de antes. Devolve se mudou.
    pub fn toggle(&mut self, i: usize, panels: &[PanelSpec]) -> bool {
        self.ensure(panels);
        if !panels.get(i).is_some_and(|p| p.collapsible) {
            return false;
        }
        self.collapsed[i] = !self.collapsed[i];
        true
    }

    /// Começa a arrastar a alça `handle` com o ponteiro em `pos` (eixo do splitter).
    pub fn begin_drag(&mut self, handle: usize, pos: f32, total: f32, panels: &[PanelSpec]) {
        self.ensure(panels);
        let start = self.layout(total, panels);
        self.drag = Some(Drag { handle, origin: pos, start });
    }

    /// Ponteiro em `pos` durante o arraste: recalcula a partir do início (sem acumular
    /// erro) e grava os tamanhos no mesmo tipo de antes. Devolve se algo mudou.
    pub fn drag_to(&mut self, pos: f32, total: f32, panels: &[PanelSpec]) -> bool {
        let Some(d) = &self.drag else { return false };
        let next = drag(&d.start, panels, &self.collapsed, d.handle, pos - d.origin);
        let before = self.layout(total, panels);
        if next.iter().zip(&before).all(|(a, b)| (a - b).abs() < 0.01) {
            return false;
        }
        self.store(&next, total, panels);
        true
    }

    pub fn end_drag(&mut self) {
        self.drag = None;
    }

    /// Termina o arraste e devolve os tamanhos finais em px, ou `None` se não havia arraste
    /// ou se ele não mudou nada (clique sem mover, ou voltou ao ponto de partida).
    pub fn finish_drag(&mut self, total: f32, panels: &[PanelSpec]) -> Option<Vec<f32>> {
        let start = self.drag.take()?.start;
        let now = self.layout(total, panels);
        now.iter().zip(&start).any(|(a, b)| (a - b).abs() >= 0.01).then_some(now)
    }

    /// Frações `0..1` de cada painel no espaço `total` (ver [`split_fractions`]).
    pub fn fractions(&self, total: f32, panels: &[PanelSpec]) -> Vec<f32> {
        split_fractions(&self.layout(total, panels))
    }

    pub fn dragging(&self) -> Option<usize> {
        self.drag.as_ref().map(|d| d.handle)
    }

    /// Grava tamanhos em px mantendo o tipo de cada painel (fração continua fração).
    /// Painéis recolhidos mantêm o tamanho de antes de recolher.
    fn store(&mut self, px: &[f32], total: f32, panels: &[PanelSpec]) {
        self.ensure(panels);
        for (i, &v) in px.iter().enumerate() {
            if self.collapsed[i] {
                continue;
            }
            self.sizes[i] = match self.sizes[i] {
                PanelSize::Fraction(_) if total > 0.0 => PanelSize::Fraction(v / total),
                _ => PanelSize::Px(v),
            };
        }
    }
}
