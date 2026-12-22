//! Plano de execução puro: árvore em arena, métricas, barras, flame graph e deltas.
use crate::components::data::NodeId;
use crate::labels::labels;
use std::collections::HashMap;

/// Gravidade de um selo: escolhe a cor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeTone {
    Info,
    #[default]
    Warning,
    Error,
}

/// Selo ao lado do rótulo de um nó (varredura completa, estimativa errada...).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanBadge {
    pub label: String,
    /// Explicação curta, em texto discreto depois do selo.
    pub hint: String,
    pub tone: BadgeTone,
}

impl PlanBadge {
    pub fn new(label: impl Into<String>, tone: BadgeTone) -> Self {
        Self { label: label.into(), hint: String::new(), tone }
    }

    pub fn info(label: impl Into<String>) -> Self {
        Self::new(label, BadgeTone::Info)
    }

    pub fn warning(label: impl Into<String>) -> Self {
        Self::new(label, BadgeTone::Warning)
    }

    pub fn error(label: impl Into<String>) -> Self {
        Self::new(label, BadgeTone::Error)
    }

    pub fn hint(mut self, h: impl Into<String>) -> Self {
        self.hint = h.into();
        self
    }
}

/// Texto solto vira um aviso.
impl From<&str> for PlanBadge {
    fn from(s: &str) -> Self {
        Self::warning(s)
    }
}

impl From<String> for PlanBadge {
    fn from(s: String) -> Self {
        Self::warning(s)
    }
}

/// Um nó do plano como o app o descreve (estilo EXPLAIN ANALYZE). `cost` e `time_ms`
/// são totais do nó (incluem os filhos), como o Postgres reporta. `None` = o banco não
/// informou (EXPLAIN sem ANALYZE não tem tempo; o SQLite não tem nem custo).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlanNode {
    pub label: String,
    pub detail: String,
    pub cost: Option<f64>,
    pub time_ms: Option<f64>,
    pub rows: Option<u64>,
    /// Linhas extras abaixo do rótulo (condições, buffers...).
    pub detail_lines: Vec<String>,
    pub badges: Vec<PlanBadge>,
    pub children: Vec<PlanNode>,
}

impl PlanNode {
    /// Aceita números ou `Option`: `new("Scan", 10.0, None, 50)`.
    pub fn new(label: impl Into<String>, cost: impl Into<Option<f64>>, time_ms: impl Into<Option<f64>>, rows: impl Into<Option<u64>>) -> Self {
        Self { label: label.into(), cost: cost.into(), time_ms: time_ms.into(), rows: rows.into(), ..Default::default() }
    }

    pub fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = d.into();
        self
    }

    /// Linhas extras abaixo do rótulo, somadas às que já existem.
    pub fn detail_lines(mut self, lines: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.detail_lines.extend(lines.into_iter().map(Into::into));
        self
    }

    /// Selo ao lado do rótulo. Um texto vira aviso; para outra gravidade ou explicação,
    /// `PlanBadge::error("...").hint("...")`.
    pub fn badge(mut self, b: impl Into<PlanBadge>) -> Self {
        self.badges.push(b.into());
        self
    }

    /// Gravidade mais alta entre os selos.
    pub fn tone(&self) -> Option<BadgeTone> {
        self.badges.iter().map(|b| b.tone).max_by_key(|t| *t as u8)
    }

    /// Valor na métrica, se o banco informou.
    pub fn metric(&self, m: Metric) -> Option<f64> {
        match m {
            Metric::Cost => self.cost,
            Metric::Time => self.time_ms,
        }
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
    roots: Vec<NodeId>,
    children: Vec<Vec<NodeId>>,
    parent: Vec<Option<NodeId>>,
    depth: Vec<u16>,
    /// Caminho estrutural (rótulos desde a raiz, com índice entre irmãos de mesmo rótulo).
    path: Vec<String>,
    by_path: HashMap<String, NodeId>,
}

impl Plan {
    pub fn new(root: PlanNode) -> Self {
        Self::from_roots([root])
    }

    /// Plano com várias raízes (um comando que gera mais de um plano, os passos do SQLite).
    pub fn from_roots(roots: impl IntoIterator<Item = PlanNode>) -> Self {
        let mut p = Plan::default();
        for (k, r) in roots.into_iter().enumerate() {
            // O caminho da raiz é a posição, não o rótulo: trocar "Sort" por "Limit" no topo
            // ainda compara as duas raízes.
            let path = if k == 0 { String::new() } else { format!("#{k}") };
            let id = p.push(r, None, 0, path);
            p.roots.push(id);
        }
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

    pub fn roots(&self) -> &[NodeId] {
        &self.roots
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

    pub fn ids(&self) -> impl DoubleEndedIterator<Item = NodeId> + use<> {
        0..self.nodes.len() as NodeId
    }

    /// Total do nó na métrica (0 quando ausente; ver `PlanNode::metric`).
    pub fn value(&self, id: NodeId, m: Metric) -> f64 {
        self.node(id).metric(m).unwrap_or(0.0).max(0.0)
    }

    /// Algum nó informa a métrica?
    pub fn has(&self, m: Metric) -> bool {
        self.nodes.iter().any(|n| n.metric(m).is_some())
    }

    /// Soma das raízes na métrica; `None` se nenhuma informa.
    pub fn total(&self, m: Metric) -> Option<f64> {
        self.roots.iter().filter_map(|&r| self.node(r).metric(m)).reduce(|a, b| a + b)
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

    /// Nó com mais valor próprio (o gargalo). `None` se nenhum tem valor.
    pub fn hottest(&self, m: Metric) -> Option<NodeId> {
        self.ids().filter(|&i| self.self_value(i, m) > 0.0).max_by(|&a, &b| self.self_value(a, m).total_cmp(&self.self_value(b, m)))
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
/// Várias raízes dividem a largura. Nó sem valor pesa a soma dos filhos; onde ninguém tem
/// valor, os irmãos dividem por igual.
/// Retângulos com largura abaixo de `min_w` (fração) são omitidos com os descendentes.
pub fn flame_layout(plan: &Plan, m: Metric, min_w: f32) -> Vec<FlameRect> {
    let mut out = Vec::new();
    let hot = plan.ids().map(|i| plan.self_value(i, m)).fold(0.0, f64::max);
    // Pré-ordem: de trás para frente os filhos já estão prontos.
    let mut span = vec![0.0f64; plan.len()];
    for id in plan.ids().rev() {
        span[id as usize] = match plan.node(id).metric(m) {
            Some(v) => v.max(0.0),
            None => plan.children(id).iter().map(|&c| span[c as usize]).sum(),
        };
    }
    let split = |ids: &[NodeId], x: f32, w: f32, total: f64| {
        let sum: f64 = ids.iter().map(|&c| span[c as usize]).sum();
        let scale = sum.max(total);
        let mut cx = x;
        let mut next = Vec::with_capacity(ids.len());
        for &c in ids {
            let share = if scale > 0.0 { (span[c as usize] / scale) as f32 } else { 1.0 / ids.len() as f32 };
            next.push((c, cx, w * share));
            cx += w * share;
        }
        next.reverse();
        next
    };
    let mut stack: Vec<(NodeId, f32, f32)> = split(plan.roots(), 0.0, 1.0, 0.0);
    while let Some((id, x, w)) = stack.pop() {
        if w < min_w {
            continue;
        }
        out.push(FlameRect { id, depth: plan.depth(id), x, w, heat: bar_fraction(plan.self_value(id, m), hot) });
        stack.extend(split(plan.children(id), x, w, span[id as usize]));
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

    /// "−35%", "+120%", "=" ou "novo" (`Labels::plan_new`).
    pub fn label(&self) -> String {
        match self.ratio() {
            Some(r) if r.abs() < 0.005 => "=".into(),
            Some(r) => {
                let p = (r * 100.0).round() as i64;
                if p < 0 { format!("−{}%", -p) } else { format!("+{p}%") }
            }
            None if self.after > 0.0 => labels().plan_new.into(),
            None => "=".into(),
        }
    }
}

/// O par de `id` (de `after`) em `before`, pelo caminho estrutural.
pub(crate) fn pair(before: &Plan, after: &Plan, id: NodeId) -> Option<NodeId> {
    before.find_path(&after.path[id as usize])
}

/// Delta de cada nó de `after` contra o nó de mesmo caminho em `before`
/// (`None` = nó sem par: operação nova).
pub fn compare(before: &Plan, after: &Plan, m: Metric) -> Vec<Option<Delta>> {
    after
        .ids()
        .map(|id| pair(before, after, id).map(|b| Delta { before: before.value(b, m), after: after.value(id, m) }))
        .collect()
}
