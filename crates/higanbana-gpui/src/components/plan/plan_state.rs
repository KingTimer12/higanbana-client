//! `PlanState`: o plano, a expansão (via `TreeState`), a métrica e a comparação.
use super::plan::{merge, Change, Delta, Merged, Metric, Plan, PlanNode};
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
    /// Os dois planos numa árvore só (vazio se falta um deles).
    merged: Merged,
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
        self.rematch();
        self.expand_all();
    }

    /// Troca o plano anterior (`None` tira a comparação). Os passos que só ele tem aparecem na
    /// `TreeTable`, abertos, no lugar de onde saíram. O que estava fechado continua fechado, menos
    /// o passo que não tinha filhos e ganhou os que sumiram: esse abre.
    pub fn set_baseline(&mut self, before: Option<PlanNode>) {
        self.replace_baseline(before.map(Plan::new));
    }

    /// Plano anterior com várias raízes (a raiz k compara com a raiz k). Vazio tira a comparação.
    pub fn set_baseline_roots(&mut self, before: impl IntoIterator<Item = PlanNode>) {
        self.replace_baseline(Some(Plan::from_roots(before)).filter(|p| !p.is_empty()));
    }

    fn replace_baseline(&mut self, before: Option<Plan>) {
        let n = self.plan.len() as NodeId;
        let leaves: Vec<NodeId> = (0..n).filter(|&id| !self.has_children(id)).collect();
        self.baseline = before;
        self.rematch();
        // Os ids dos que sumiram eram do plano anterior que saiu.
        if self.tree.focus.is_some_and(|id| id >= n) {
            self.tree.clear_selection();
            self.tree.focus = None;
        }
        let gone = leaves.into_iter().chain(n..self.merged.children.len() as NodeId).filter(|&id| self.has_children(id));
        let open: Vec<NodeId> = self.tree.expanded().iter().copied().filter(|&id| id < n && self.has_children(id)).chain(gone).collect();
        self.tree.set_expanded(open);
    }

    /// Casa os dois planos de novo (um deles mudou).
    fn rematch(&mut self) {
        self.generation += 1;
        self.merged = self.baseline.as_ref().filter(|_| !self.plan.is_empty()).map(|b| merge(b, &self.plan)).unwrap_or_default();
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
        self.metric = m;
    }

    /// O que houve com o passo de uma linha de `rows` desde o plano anterior (`None` sem ele).
    pub fn change(&self, id: NodeId) -> Option<Change> {
        self.baseline.as_ref()?;
        let Some(before) = self.merged.before.get(id as usize) else {
            return self.node(id).map(|_| Change::Removed);
        };
        Some(match before.and_then(|b| self.baseline.as_ref().map(|p| p.node(b))) {
            None => Change::Added,
            Some(b) => {
                let a = self.plan.node(id);
                if a.label == b.label && a.detail == b.detail { Change::Same } else { Change::Replaced }
            }
        })
    }

    /// O passo do plano anterior que casa com `id` (com `Change::Replaced`, o que estava no lugar).
    pub fn before(&self, id: NodeId) -> Option<&PlanNode> {
        let b = (*self.merged.before.get(id as usize)?)?;
        self.baseline.as_ref().map(|p| p.node(b))
    }

    /// O passo de uma linha de `rows`: do plano atual ou, se sumiu, do anterior (sem os filhos,
    /// que saem em `rows`).
    pub fn node(&self, id: NodeId) -> Option<&PlanNode> {
        let n = self.plan.len() as NodeId;
        if id < n {
            return Some(self.plan.node(id));
        }
        self.baseline.as_ref().filter(|b| id - n < b.len() as NodeId).map(|b| b.node(id - n))
    }

    /// Passos que só o plano anterior tem, com a profundidade na árvore casada.
    pub(crate) fn removed(&self) -> Vec<(NodeId, u16)> {
        let n = self.plan.len() as NodeId;
        let mut out = Vec::new();
        let mut stack: Vec<(NodeId, u16)> = self.merged.roots.iter().map(|&r| (r, 0)).collect();
        while let Some((id, depth)) = stack.pop() {
            if id >= n {
                out.push((id, depth));
            }
            stack.extend(self.merged.children[id as usize].iter().map(|&c| (c, depth + 1)));
        }
        out
    }

    fn is_merged(&self) -> bool {
        !self.merged.children.is_empty()
    }

    fn has_children(&self, id: NodeId) -> bool {
        !self.kids(id).is_empty()
    }

    fn kids(&self, id: NodeId) -> &[NodeId] {
        if self.is_merged() { &self.merged.children[id as usize] } else { self.plan.children(id) }
    }

    /// Delta do nó contra o plano anterior, na métrica ativa: `None` sem comparação (nem plano
    /// anterior, nem valor de um dos lados); `Some(None)` nó novo.
    pub fn delta(&self, id: NodeId) -> Option<Option<Delta>> {
        self.delta_in(id, self.metric)
    }

    /// `delta` numa métrica qualquer, sem trocar a ativa.
    pub fn delta_in(&self, id: NodeId, m: Metric) -> Option<Option<Delta>> {
        self.delta_by(id, |n| n.metric(m).map(|v| v.max(0.0)))
    }

    /// `delta` do número de linhas.
    pub fn delta_rows(&self, id: NodeId) -> Option<Option<Delta>> {
        self.delta_by(id, |n| n.rows.map(|r| r as f64))
    }

    fn delta_by(&self, id: NodeId, value: impl Fn(&PlanNode) -> Option<f64>) -> Option<Option<Delta>> {
        let b = self.baseline.as_ref()?;
        let Some(before) = *self.merged.before.get(id as usize)? else {
            return Some(None);
        };
        Some(Some(Delta { before: value(b.node(before))?, after: value(self.plan.node(id))? }))
    }

    pub fn toggle(&mut self, id: NodeId) {
        if self.has_children(id) {
            self.tree.toggle(id);
        }
    }

    pub fn expand_all(&mut self) {
        let total = self.plan.len().max(self.merged.children.len()) as NodeId;
        let ids: Vec<NodeId> = (0..total).filter(|&i| self.has_children(i)).collect();
        self.tree.set_expanded(ids);
    }

    pub fn collapse_all(&mut self) {
        self.tree.set_expanded([]);
    }

    /// Nó escolhido (clique ou setas). Um passo que só o plano anterior tem não está em `plan`:
    /// aqui dá `None`, e `selected_node` o devolve.
    pub fn selected(&self) -> Option<NodeId> {
        self.tree.focus.filter(|&id| id < self.plan.len() as NodeId)
    }

    /// O passo escolhido, também quando ele só existe no plano anterior.
    pub fn selected_node(&self) -> Option<&PlanNode> {
        self.node(self.tree.focus?)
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
    pub(crate) fn widths(&self, size: f32, measure: impl FnOnce() -> (f32, f32)) -> (f32, f32) {
        if let Some((g, s, w)) = self.width.get()
            && g == self.generation
            && s == size.to_bits()
        {
            return w;
        }
        let w = measure();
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
        let lines = |r: &FlatRow| if matches!(r.kind, RowKind::Node { .. }) { self.node(r.id).map_or(0, |n| n.detail_lines.len()) } else { 0 };
        let a = if rows.iter().all(|r| lines(r) == 0) {
            Axis1D::uniform(rows.len(), PLAN_ROW_H, 0.0)
        } else {
            let sizes: Vec<f32> = rows.iter().map(|r| row_height(lines(r))).collect();
            Axis1D::from_sizes(&sizes, 0.0)
        };
        *cache = Some((rows.clone(), a.clone()));
        a
    }

    /// Linhas visíveis (com cache do `TreeState`). Com plano anterior, também as dos passos que
    /// sumiram: os ids delas não são de `plan`, use `node(id)` e `change(id)`.
    pub fn rows(&self) -> Rc<[FlatRow]> {
        let roots = if self.is_merged() { &self.merged.roots } else { self.plan.roots() };
        self.tree.rows(
            self.generation,
            roots,
            |id| if self.has_children(id) { Children::Nodes(self.kids(id)) } else { Children::Leaf },
            |id| self.node(id).map_or("", |n| n.label.as_str()),
        )
    }
}

/// Altura de uma linha com `n` linhas de detalhe.
fn row_height(n: usize) -> f32 {
    if n == 0 { PLAN_ROW_H } else { PLAN_ROW_H + n as f32 * DETAIL_LINE_H + 4.0 }
}
