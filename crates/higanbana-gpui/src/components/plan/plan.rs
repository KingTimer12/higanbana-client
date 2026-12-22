//! Plano de execução puro: árvore em arena, métricas, barras, flame graph e deltas.
use crate::components::data::NodeId;
use crate::labels::labels;
use std::collections::{HashMap, VecDeque};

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
            // O caminho da raiz é a posição, não o rótulo.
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

/// O que houve com um passo desde o plano anterior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// O mesmo passo, no mesmo lugar.
    Same,
    /// Outro passo no lugar (varredura que virou busca em índice): mudou o rótulo ou o `detail`.
    Replaced,
    /// Só existe no plano novo.
    Added,
    /// Só existia no plano anterior.
    Removed,
}

/// Os dois planos casados numa árvore só. Os ids do plano novo ficam como são; um passo que
/// sumiu entra com `after.len() + id no plano anterior`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Merged {
    /// Par de cada nó do plano novo no anterior.
    pub before: Vec<Option<NodeId>>,
    pub roots: Vec<NodeId>,
    /// Filhos por id da árvore casada (vazio nos ids que não aparecem).
    pub children: Vec<Vec<NodeId>>,
}

/// Casa `before` com `after`, de cima para baixo. As raízes casam pela posição; os filhos de um
/// par, primeiro pelo rótulo e `detail`, depois só pelo rótulo e, o que sobrar, na ordem (um
/// passo trocado por outro). Quem fica sem par é novo ou sumiu, com tudo que há abaixo.
pub(crate) fn merge(before: &Plan, after: &Plan) -> Merged {
    let n = after.len() as NodeId;
    let mut m = Merged { before: vec![None; after.len()], roots: Vec::new(), children: vec![Vec::new(); after.len() + before.len()] };
    // O que não casar fica como está no plano de origem.
    for id in after.ids() {
        m.children[id as usize] = after.children(id).to_vec();
    }
    for id in before.ids() {
        m.children[(n + id) as usize] = before.children(id).iter().map(|c| n + c).collect();
    }
    let by_place: Vec<Option<usize>> = (0..after.roots().len()).map(|k| (k < before.roots().len()).then_some(k)).collect();
    m.roots = interleave(before.roots(), after.roots(), &by_place, n);
    let mut stack: Vec<(NodeId, NodeId)> = before.roots().iter().copied().zip(after.roots().iter().copied()).collect();
    while let Some((b, a)) = stack.pop() {
        m.before[a as usize] = Some(b);
        let (old, new) = (before.children(b), after.children(a));
        let pairs = pair_siblings(before, after, old, new);
        m.children[a as usize] = interleave(old, new, &pairs, n);
        stack.extend(pairs.iter().zip(new).filter_map(|(p, &a)| p.map(|j| (old[j], a))));
    }
    m
}

/// Para cada um de `new`, a posição do par dele em `old`.
fn pair_siblings(before: &Plan, after: &Plan, old: &[NodeId], new: &[NodeId]) -> Vec<Option<usize>> {
    let mut pairs = vec![None; new.len()];
    let mut free = vec![true; old.len()];
    for with_detail in [true, false] {
        let key = |n: &'_ PlanNode| (n.label.clone(), if with_detail { n.detail.clone() } else { String::new() });
        let mut waiting: HashMap<(String, String), VecDeque<usize>> = HashMap::new();
        for (j, &o) in old.iter().enumerate().filter(|(j, _)| free[*j]) {
            waiting.entry(key(before.node(o))).or_default().push_back(j);
        }
        for (k, &a) in new.iter().enumerate() {
            if pairs[k].is_none()
                && let Some(j) = waiting.get_mut(&key(after.node(a))).and_then(VecDeque::pop_front)
            {
                pairs[k] = Some(j);
                free[j] = false;
            }
        }
    }
    let mut left = (0..old.len()).filter(|&j| free[j]);
    for p in pairs.iter_mut().filter(|p| p.is_none()) {
        *p = left.next();
    }
    pairs
}

/// Os irmãos de `new` com os que sumiram de `old` no meio, cada um depois do vizinho de cima dele.
fn interleave(old: &[NodeId], new: &[NodeId], pairs: &[Option<usize>], n: NodeId) -> Vec<NodeId> {
    let mut place = vec![None; old.len()];
    for (k, j) in pairs.iter().enumerate() {
        if let Some(j) = j {
            place[*j] = Some(k);
        }
    }
    // `gone[k]`: os que sumiram e vão antes do k-ésimo de `new`.
    let mut gone = vec![Vec::new(); new.len() + 1];
    let mut at = 0;
    for (j, &o) in old.iter().enumerate() {
        match place[j] {
            Some(k) => at = k + 1,
            None => gone[at].push(n + o),
        }
    }
    let mut out = Vec::with_capacity(old.len().max(new.len()));
    for (k, g) in gone.into_iter().enumerate() {
        out.extend(g);
        out.extend(new.get(k));
    }
    out
}

/// Delta de cada nó de `after` contra o par dele em `before` (`None` = nó sem par: operação
/// nova). Um passo trocado por outro no mesmo lugar compara com o que estava lá.
pub fn compare(before: &Plan, after: &Plan, m: Metric) -> Vec<Option<Delta>> {
    deltas(before, after, &merge(before, after), m)
}

pub(crate) fn deltas(before: &Plan, after: &Plan, merged: &Merged, m: Metric) -> Vec<Option<Delta>> {
    after.ids().zip(&merged.before).map(|(id, b)| b.map(|b| Delta { before: before.value(b, m), after: after.value(id, m) })).collect()
}
