//! Plano de execução puro: árvore em arena, métricas, barras, flame graph e deltas.
use crate::components::data::NodeId;
use std::collections::HashMap;

/// Um nó do plano como o app o descreve (estilo EXPLAIN ANALYZE). `cost` e `time_ms`
/// são totais do nó (incluem os filhos), como o Postgres reporta.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlanNode {
    pub label: String,
    pub detail: String,
    pub cost: f64,
    pub time_ms: f64,
    pub rows: u64,
    pub children: Vec<PlanNode>,
}

impl PlanNode {
    pub fn new(label: impl Into<String>, cost: f64, time_ms: f64, rows: u64) -> Self {
        Self { label: label.into(), cost, time_ms, rows, ..Default::default() }
    }

    pub fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = d.into();
        self
    }

    pub fn child(mut self, c: PlanNode) -> Self {
        self.children.push(c);
        self
    }
}

/// Métrica das barras e do flame graph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Metric {
    #[default]
    Cost,
    Time,
}

/// Plano achatado numa arena: `NodeId` é o índice (pré-ordem).
#[derive(Clone, Debug, Default)]
pub struct Plan {
    nodes: Vec<PlanNode>,
    children: Vec<Vec<NodeId>>,
    parent: Vec<Option<NodeId>>,
    depth: Vec<u16>,
    /// Caminho estrutural (rótulos desde a raiz, com índice entre irmãos de mesmo rótulo).
    path: Vec<String>,
    by_path: HashMap<String, NodeId>,
}

impl Plan {
    pub fn new(root: PlanNode) -> Self {
        let mut p = Plan::default();
        p.push(root, None, 0, String::new());
        p
    }

    fn push(&mut self, mut n: PlanNode, parent: Option<NodeId>, depth: u16, path: String) -> NodeId {
        let id = self.nodes.len() as NodeId;
        let kids = std::mem::take(&mut n.children);
        self.nodes.push(n);
        self.children.push(Vec::new());
        self.parent.push(parent);
        self.depth.push(depth);
        self.path.push(path.clone());
        self.by_path.insert(path.clone(), id);
        let mut seen: Vec<(String, usize)> = Vec::new();
        for k in kids {
            let nth = match seen.iter_mut().find(|(l, _)| *l == k.label) {
                Some((_, c)) => {
                    *c += 1;
                    *c
                }
                None => {
                    seen.push((k.label.clone(), 0));
                    0
                }
            };
            let p = format!("{path}/{}#{nth}", k.label);
            let c = self.push(k, Some(id), depth + 1, p);
            self.children[id as usize].push(c);
        }
        id
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Raízes (zero ou uma).
    pub fn roots(&self) -> &[NodeId] {
        if self.nodes.is_empty() { &[] } else { &[0] }
    }

    pub fn node(&self, id: NodeId) -> &PlanNode {
        &self.nodes[id as usize]
    }

    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.children[id as usize]
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.parent[id as usize]
    }

    pub fn depth(&self, id: NodeId) -> u16 {
        self.depth[id as usize]
    }

    pub fn ids(&self) -> impl Iterator<Item = NodeId> {
        0..self.nodes.len() as NodeId
    }

    /// Total do nó na métrica.
    pub fn value(&self, id: NodeId, m: Metric) -> f64 {
        let n = self.node(id);
        let v = match m {
            Metric::Cost => n.cost,
            Metric::Time => n.time_ms,
        };
        v.max(0.0)
    }

    /// Valor próprio: total menos os filhos (nunca negativo).
    pub fn self_value(&self, id: NodeId, m: Metric) -> f64 {
        let kids: f64 = self.children(id).iter().map(|&c| self.value(c, m)).sum();
        (self.value(id, m) - kids).max(0.0)
    }

    /// Maior total (a escala das barras).
    pub fn max_value(&self, m: Metric) -> f64 {
        self.ids().map(|i| self.value(i, m)).fold(0.0, f64::max)
    }

    /// Nó com mais valor próprio (o gargalo).
    pub fn hottest(&self, m: Metric) -> Option<NodeId> {
        self.ids().max_by(|&a, &b| self.self_value(a, m).total_cmp(&self.self_value(b, m)))
    }

    /// Id do nó com o mesmo caminho estrutural.
    pub fn find_path(&self, path: &str) -> Option<NodeId> {
        self.by_path.get(path).copied()
    }
}

/// Fração 0..=1 de `value` em `max` (largura da barra que cresce da esquerda).
pub fn bar_fraction(value: f64, max: f64) -> f32 {
    if max.is_nan() || max <= 0.0 || !value.is_finite() {
        return 0.0;
    }
    (value / max).clamp(0.0, 1.0) as f32
}

/// Cor da barra de custo para a intensidade relativa `heat` (0..=1, o valor sobre o maior do plano):
/// do `success` (barato) ao `warning` e ao `destructive` (o mais caro), interpolada pelo tema, com
/// opacidade que cresce junto para as barras quentes se destacarem. Função pura.
pub fn heat_color(theme: &crate::theme::Theme, heat: f32) -> crate::color::Color {
    let h = if heat.is_finite() { heat.clamp(0.0, 1.0) } else { 0.0 };
    let c = if h < 0.5 { theme.success.lerp(theme.warning, h * 2.0) } else { theme.warning.lerp(theme.destructive, (h - 0.5) * 2.0) };
    c.alpha(0.30 + 0.40 * h)
}

/// Um retângulo do flame graph em frações da largura total.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlameRect {
    pub id: NodeId,
    pub depth: u16,
    pub x: f32,
    pub w: f32,
    /// Valor próprio / maior valor próprio (0..=1), para a cor.
    pub heat: f32,
}

/// Layout do flame graph (raiz embaixo é escolha do render): cada filho ocupa a fração do
/// seu total dentro da faixa do pai; se os filhos somam mais que o pai, são normalizados.
/// Retângulos com largura abaixo de `min_w` (fração) são omitidos com os descendentes.
pub fn flame_layout(plan: &Plan, m: Metric, min_w: f32) -> Vec<FlameRect> {
    let mut out = Vec::new();
    let hot = plan.ids().map(|i| plan.self_value(i, m)).fold(0.0, f64::max);
    let mut stack: Vec<(NodeId, f32, f32)> = plan.roots().iter().map(|&r| (r, 0.0, 1.0)).collect();
    while let Some((id, x, w)) = stack.pop() {
        if w < min_w {
            continue;
        }
        out.push(FlameRect { id, depth: plan.depth(id), x, w, heat: bar_fraction(plan.self_value(id, m), hot) });
        let total = plan.value(id, m);
        let kids = plan.children(id);
        let sum: f64 = kids.iter().map(|&c| plan.value(c, m)).sum();
        let scale = if sum > total { sum } else { total };
        if scale <= 0.0 {
            continue;
        }
        let mut cx = x;
        let mut next = Vec::with_capacity(kids.len());
        for &c in kids {
            let cw = w * (plan.value(c, m) / scale) as f32;
            next.push((c, cx, cw));
            cx += cw;
        }
        stack.extend(next.into_iter().rev());
    }
    out
}

/// Comparação de um nó com o plano anterior.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delta {
    pub before: f64,
    pub after: f64,
}

/// Melhor, pior ou igual (dentro da tolerância).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trend {
    Better,
    Worse,
    Same,
}

/// Variação abaixo disso (fração) conta como igual.
pub const SAME_TOLERANCE: f64 = 0.05;

impl Delta {
    /// Variação relativa (`after/before - 1`); `None` com `before` zero.
    pub fn ratio(&self) -> Option<f64> {
        (self.before > 0.0).then(|| self.after / self.before - 1.0)
    }

    pub fn trend(&self) -> Trend {
        match self.ratio() {
            Some(r) if r <= -SAME_TOLERANCE => Trend::Better,
            Some(r) if r >= SAME_TOLERANCE => Trend::Worse,
            Some(_) => Trend::Same,
            None if self.after > 0.0 => Trend::Worse,
            None => Trend::Same,
        }
    }

    /// "−35%", "+120%", "=" ou "novo".
    pub fn label(&self) -> String {
        match self.ratio() {
            Some(r) if r.abs() < 0.005 => "=".into(),
            Some(r) => {
                let p = (r * 100.0).round() as i64;
                if p < 0 { format!("−{}%", -p) } else { format!("+{p}%") }
            }
            None if self.after > 0.0 => "novo".into(),
            None => "=".into(),
        }
    }
}

/// Delta de cada nó de `after` contra o nó de mesmo caminho em `before`
/// (`None` = nó sem par: operação nova).
pub fn compare(before: &Plan, after: &Plan, m: Metric) -> Vec<Option<Delta>> {
    after
        .ids()
        .map(|id| before.find_path(&after.path[id as usize]).map(|b| Delta { before: before.value(b, m), after: after.value(id, m) }))
        .collect()
}
