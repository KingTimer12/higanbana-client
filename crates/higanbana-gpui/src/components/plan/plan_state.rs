//! `PlanState`: o plano, a expansão (via `TreeState`), a métrica e a comparação.
use super::plan::{compare, Delta, Metric, Plan, PlanNode};
use crate::components::data::{Children, FlatRow, NodeId, TreeState};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Default)]
pub struct PlanState {
    plan: Plan,
    baseline: Option<Plan>,
    deltas: Vec<Option<Delta>>,
    metric: Metric,
    generation: u64,
    /// Expansão e cache do achatamento (reusa a `TreeView`).
    pub tree: TreeState,
    /// Largura medida da coluna da árvore por (geração, tamanho da fonte em bits).
    width: Cell<Option<(u64, u32, f32)>>,
}

impl PlanState {
    /// Plano com todos os nós abertos.
    pub fn new(root: PlanNode) -> Self {
        let mut s = Self::default();
        s.set_plan(Some(root));
        s
    }

    /// Plano anterior para comparar (deltas coloridos).
    pub fn with_baseline(mut self, before: PlanNode) -> Self {
        self.set_baseline(Some(before));
        self
    }

    /// Troca o plano (ou limpa com `None`) e abre todos os nós.
    pub fn set_plan(&mut self, root: Option<PlanNode>) {
        self.plan = root.map(Plan::new).unwrap_or_default();
        self.generation += 1;
        self.expand_all();
        self.recompare();
    }

    pub fn set_baseline(&mut self, before: Option<PlanNode>) {
        self.baseline = before.map(Plan::new);
        self.recompare();
    }

    fn recompare(&mut self) {
        self.deltas = match &self.baseline {
            Some(b) => compare(b, &self.plan, self.metric),
            None => Vec::new(),
        };
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    pub fn is_empty(&self) -> bool {
        self.plan.is_empty()
    }

    pub fn has_baseline(&self) -> bool {
        self.baseline.is_some()
    }

    pub fn metric(&self) -> Metric {
        self.metric
    }

    pub fn set_metric(&mut self, m: Metric) {
        if self.metric != m {
            self.metric = m;
            self.recompare();
        }
    }

    /// Delta do nó contra o plano anterior: `None` sem comparação; `Some(None)` nó novo.
    pub fn delta(&self, id: NodeId) -> Option<Option<Delta>> {
        self.baseline.as_ref()?;
        self.deltas.get(id as usize).copied()
    }

    pub fn toggle(&mut self, id: NodeId) {
        if !self.plan.children(id).is_empty() {
            self.tree.toggle(id);
        }
    }

    pub fn expand_all(&mut self) {
        let ids: Vec<NodeId> = self.plan.ids().filter(|&i| !self.plan.children(i).is_empty()).collect();
        self.tree.set_expanded(ids);
    }

    pub fn collapse_all(&mut self) {
        self.tree.set_expanded([]);
    }

    /// Largura da coluna da árvore, medida uma vez por plano e tamanho de fonte.
    pub(crate) fn tree_width(&self, size: f32, measure: impl FnOnce(&Plan) -> f32) -> f32 {
        if let Some((g, s, w)) = self.width.get()
            && g == self.generation
            && s == size.to_bits()
        {
            return w;
        }
        let w = measure(&self.plan);
        self.width.set(Some((self.generation, size.to_bits(), w)));
        w
    }

    /// Linhas visíveis (com cache do `TreeState`).
    pub fn rows(&self) -> Rc<[FlatRow]> {
        let p = &self.plan;
        self.tree.rows(
            self.generation,
            p.roots(),
            |id| if p.children(id).is_empty() { Children::Leaf } else { Children::Nodes(p.children(id)) },
            |id| p.node(id).label.as_str(),
        )
    }
}
