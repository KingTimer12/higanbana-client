//! `PlanState`: o plano, a expansão (via `TreeState`), a métrica e a comparação.
use super::plan::{compare, pair, Delta, Metric, Plan, PlanNode};
use super::tree_table::{DETAIL_LINE_H, PLAN_ROW_H};
use crate::components::data::{Children, FlatRow, NodeId, RowKind, TreeKey, TreeState};
use crate::components::list::Axis1D;
use crate::input::{Key, KeyEvent};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Default)]
pub struct PlanState {
    plan: Plan,
    baseline: Option<Plan>,
    /// Por nó: `None` sem comparação possível (valor ausente), `Some(None)` nó novo.
    deltas: Vec<Option<Option<Delta>>>,
    metric: Metric,
    generation: u64,
    /// Expansão e cache do achatamento (reusa a `TreeView`).
    pub tree: TreeState,
    /// Larguras medidas (coluna da árvore, linhas de detalhe) por (geração, fonte em bits).
    width: Cell<Option<(u64, u32, (f32, f32))>>,
    /// Alturas das linhas da última `rows()` (só com `detail_lines`).
    axis: RefCell<Option<(Rc<[FlatRow]>, Axis1D)>>,
}

impl PlanState {
    /// Plano com todos os nós abertos.
    pub fn new(root: PlanNode) -> Self {
        let mut s = Self::default();
        s.set_plan(Some(root));
        s
    }

    /// Plano com várias raízes, todos os nós abertos.
    pub fn from_roots(roots: impl IntoIterator<Item = PlanNode>) -> Self {
        let mut s = Self::default();
        s.set_roots(roots);
        s
    }

    /// Plano anterior para comparar (deltas coloridos).
    pub fn with_baseline(mut self, before: PlanNode) -> Self {
        self.set_baseline(Some(before));
        self
    }

    /// Troca o plano (ou limpa com `None`) e abre todos os nós.
    pub fn set_plan(&mut self, root: Option<PlanNode>) {
        self.set_roots(root);
    }

    /// Troca o plano por outro com qualquer número de raízes (nenhuma limpa).
    pub fn set_roots(&mut self, roots: impl IntoIterator<Item = PlanNode>) {
        self.plan = Plan::from_roots(roots);
        self.generation += 1;
        // Os ids são posições: os do plano antigo não valem no novo.
        self.tree.clear_selection();
        self.tree.focus = None;
        // Sem a métrica atual em nó nenhum, usa a outra (EXPLAIN sem custo, só tempo).
        let other = match self.metric {
            Metric::Cost => Metric::Time,
            Metric::Time => Metric::Cost,
        };
        if !self.plan.has(self.metric) && self.plan.has(other) {
            self.metric = other;
        }
        self.expand_all();
        self.recompare();
    }

    pub fn set_baseline(&mut self, before: Option<PlanNode>) {
        self.baseline = before.map(Plan::new);
        self.recompare();
    }

    /// Plano anterior com várias raízes (a raiz k compara com a raiz k). Vazio tira a comparação.
    pub fn set_baseline_roots(&mut self, before: impl IntoIterator<Item = PlanNode>) {
        self.baseline = Some(Plan::from_roots(before)).filter(|p| !p.is_empty());
        self.recompare();
    }

    fn recompare(&mut self) {
        self.deltas = match &self.baseline {
            Some(b) => {
                let known = |id: NodeId| self.plan.node(id).metric(self.metric).is_some();
                let had = |id: NodeId| pair(b, &self.plan, id).is_none_or(|p| b.node(p).metric(self.metric).is_some());
                compare(b, &self.plan, self.metric).into_iter().zip(self.plan.ids()).map(|(d, id)| (d.is_none() || (known(id) && had(id))).then_some(d)).collect()
            }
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

    /// Delta do nó contra o plano anterior: `None` sem comparação (nem plano anterior, nem
    /// valor de um dos lados); `Some(None)` nó novo.
    pub fn delta(&self, id: NodeId) -> Option<Option<Delta>> {
        self.baseline.as_ref()?;
        self.deltas.get(id as usize).copied().flatten()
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

    /// Nó escolhido (clique ou setas).
    pub fn selected(&self) -> Option<NodeId> {
        self.tree.focus
    }

    /// Setas, Home/End, PgUp/PgDn, ←/→ (fecha/abre ou vai ao pai/filho), Enter (abre ou
    /// fecha) e letras. Devolve `(tratou, linha para manter à vista)`.
    pub(crate) fn key(&mut self, ev: &KeyEvent, page: usize) -> (bool, Option<usize>) {
        // Escolher tudo não serve para um plano, e Shift não estende: é um nó por vez.
        if ev.mods.command() || ev.mods.ctrl || ev.mods.alt || matches!(ev.key, Key::Tab) {
            return (false, None);
        }
        let mut ev = ev.clone();
        ev.mods.shift = false;
        let rows = self.rows();
        match self.tree.key(&ev, &rows, page) {
            TreeKey::Ignored => (false, None),
            TreeKey::Moved(i) => (true, Some(i)),
            TreeKey::Activate(id) => {
                self.toggle(id);
                (true, None)
            }
            _ => (true, None),
        }
    }

    /// Larguras `(coluna da árvore, linhas de detalhe)`, medidas uma vez por plano e fonte.
    pub(crate) fn widths(&self, size: f32, measure: impl FnOnce(&Plan) -> (f32, f32)) -> (f32, f32) {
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

    /// Eixo das linhas de `rows` (a última `rows()`): uniforme sem `detail_lines`, senão
    /// montado uma vez por achatamento.
    pub(crate) fn axis(&self, rows: &Rc<[FlatRow]>) -> Axis1D {
        let mut cache = self.axis.borrow_mut();
        if let Some((r, a)) = cache.as_ref()
            && Rc::ptr_eq(r, rows)
        {
            return a.clone();
        }
        let lines = |r: &FlatRow| if matches!(r.kind, RowKind::Node { .. }) { self.plan.node(r.id).detail_lines.len() } else { 0 };
        let a = if rows.iter().all(|r| lines(r) == 0) {
            Axis1D::uniform(rows.len(), PLAN_ROW_H, 0.0)
        } else {
            let sizes: Vec<f32> = rows.iter().map(|r| row_height(lines(r))).collect();
            Axis1D::from_sizes(&sizes, 0.0)
        };
        *cache = Some((rows.clone(), a.clone()));
        a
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

/// Altura de uma linha com `n` linhas de detalhe.
fn row_height(n: usize) -> f32 {
    if n == 0 { PLAN_ROW_H } else { PLAN_ROW_H + n as f32 * DETAIL_LINE_H + 4.0 }
}
