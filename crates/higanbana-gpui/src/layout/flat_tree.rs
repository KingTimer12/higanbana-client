//! Árvore do taffy em vetores paralelos aos nós achatados: `NodeId` é o índice do nó.
//!
//! Depois de uma mudança, `settle` vai de baixo para cima: refaz as perguntas que o pai já tinha
//! feito ao nó e só sobe se alguma resposta mudou. Uma barra que cresce dentro de uma caixa de
//! tamanho fixo para ali, sem tocar no resto da janela.
use super::answers::Answers;
use super::engine::measure_leaf;
use super::measure::{MeasureCache, TextMeasurer};
use crate::tree::memo::Kept;
use crate::tree::node::{children, Node, NodeKind, NO_PARENT};
use std::collections::BinaryHeap;
use taffy::{
    compute_cached_layout, compute_flexbox_layout, compute_hidden_layout, compute_leaf_layout, compute_oof_layout, compute_root_layout, AvailableSpace,
    CacheTree, Display, Layout, LayoutContainingBlock, LayoutFlexboxContainer, LayoutInput, LayoutOutput, LayoutPartialTree, NodeId, RunMode, Size,
    Style, TraversePartialTree,
};

#[derive(Default)]
struct Slot {
    style: Style,
    /// Chave do que a medição da folha usa (texto, fonte, tamanho...); 0 nos contêineres.
    content: u64,
    answers: Answers,
    layout: Layout,
}

#[derive(Default)]
pub(super) struct FlatTree {
    slots: Vec<Slot>,
    /// Filhos de todos os nós em sequência; `spans[i]` = começo e fim dos de `i`.
    kids: Vec<NodeId>,
    spans: Vec<(u32, u32)>,
    /// Nós cujas respostas podem ter mudado (os filhos saem antes dos pais) e se foi um filho
    /// que mudou de resposta.
    dirty: BinaryHeap<(u32, bool)>,
    /// Nó que `replay` está refazendo: o layout dele é refeito por último de qualquer jeito.
    replaying: Option<u32>,
    /// Quantos nós o último layout calculou de fato.
    pub computed: u32,
}

impl FlatTree {
    pub fn style(&self, i: usize) -> &Style {
        &self.slots[i].style
    }

    pub fn layout(&self, i: usize) -> &Layout {
        &self.slots[i].layout
    }

    pub fn clear(&mut self) {
        *self = FlatTree::default();
    }

    /// Forma nova: tudo zerado, menos os trechos `kept`, que levam estilo, respostas e layout.
    pub fn reshape<V>(&mut self, nodes: &[Node<V>], kept: &[Kept]) {
        let mut old = std::mem::take(&mut self.slots);
        self.slots.resize_with(nodes.len(), Slot::default);
        for k in kept {
            for j in 0..k.len as usize {
                self.slots[k.new as usize + j] = std::mem::take(&mut old[k.old as usize + j]);
            }
        }
        self.dirty.clear();
        self.kids.clear();
        self.spans.clear();
        for i in 0..nodes.len() {
            let start = self.kids.len() as u32;
            self.kids.extend(children(nodes, i).map(NodeId::from));
            self.spans.push((start, self.kids.len() as u32));
        }
    }

    /// Troca o estilo. O pai lê o estilo do filho, então é ele quem tem de responder de novo.
    pub fn set_style(&mut self, i: usize, style: Style, parent: Option<usize>) {
        self.slots[i].style = style;
        self.slots[i].answers.clear();
        self.dirty.extend(parent.map(|p| (p as u32, false)));
    }

    /// Diz o que a folha `i` mede agora; se mudou, ela tem de responder de novo.
    pub fn set_content(&mut self, i: usize, key: u64) {
        if self.slots[i].content != key {
            self.slots[i].content = key;
            self.dirty.push((i as u32, false));
        }
    }

    fn kids(&self, i: usize) -> std::ops::Range<usize> {
        let (a, b) = self.spans[i];
        a as usize..b as usize
    }
}

/// Um cálculo em curso: a árvore, os nós e quem mede texto.
pub(super) struct Pass<'a, V> {
    pub tree: &'a mut FlatTree,
    pub nodes: &'a [Node<V>],
    pub cache: &'a mut MeasureCache,
    pub measurer: &'a mut dyn TextMeasurer,
}

impl<V> Pass<'_, V> {
    /// Calcula a partir da raiz `root` (o que não mudou sai pronto).
    pub fn run(&mut self, root: usize, space: Size<AvailableSpace>) {
        compute_root_layout(self, NodeId::from(root), space);
    }

    /// Resolve os nós sujos de baixo para cima, parando onde a resposta continua a mesma.
    pub fn settle(&mut self) {
        // Mudança espalhada: refazer pergunta por pergunta sairia mais caro que descer da raiz.
        if self.tree.dirty.len() > 4 + self.nodes.len() / 4 {
            return self.give_up();
        }
        // Subir muito também: os ancestrais seriam recalculados duas vezes.
        let mut climbs = 8 + self.nodes.len() / 16;
        while let Some((i, mut climbed)) = self.tree.dirty.pop() {
            while self.tree.dirty.peek().is_some_and(|d| d.0 == i) {
                climbed |= self.tree.dirty.pop().is_some_and(|d| d.1);
            }
            // Sem respostas: ninguém se baseou neste nó (escondido ou já marcado para refazer).
            if self.tree.slots[i as usize].answers.is_empty() || !self.replay(i as usize) {
                continue;
            }
            let parent = self.nodes[i as usize].parent;
            if parent != NO_PARENT {
                self.tree.dirty.push((parent, true));
            }
            climbs -= usize::from(climbed);
            if climbs == 0 {
                return self.give_up();
            }
        }
    }

    /// Esquece as respostas dos nós sujos e de todos os ancestrais: a raiz recalcula o caminho.
    fn give_up(&mut self) {
        let mut dirty = std::mem::take(&mut self.tree.dirty);
        for (i, _) in dirty.drain() {
            let mut at = i;
            while at != NO_PARENT {
                self.tree.slots[at as usize].answers.clear();
                at = self.nodes[at as usize].parent;
            }
        }
        self.tree.dirty = dirty;
    }

    /// Faz de novo as perguntas já respondidas por `i`. Alguma resposta mudou?
    fn replay(&mut self, i: usize) -> bool {
        let kids = self.tree.kids(i);
        for k in kids.clone() {
            let c = usize::from(self.tree.kids[k]);
            self.tree.slots[c].answers.begin_use();
        }
        let old = self.tree.slots[i].answers.take();
        self.tree.replaying = Some(i as u32);
        let mut changed = old.lost;
        for (input, size) in &old.sizes {
            changed |= self.compute_child_layout(NodeId::from(i), *input).size != *size;
        }
        // Por último: é o layout que fica escrito nos filhos.
        if let Some((input, output)) = &old.layout {
            let new = self.compute_child_layout(NodeId::from(i), *input);
            // Quem escreve o layout do nó é o pai, que pode nem ser refeito.
            self.tree.slots[i].layout.scrollable_overflow_rect = new.scrollable_overflow_rect;
            changed |= seen_by_parent(new) != seen_by_parent(output.clone());
        }
        self.tree.replaying = None;
        for k in kids {
            let c = usize::from(self.tree.kids[k]);
            self.tree.slots[c].answers.end_use();
        }
        changed
    }
}

/// A resposta como o pai a usa: do transbordo, só o que passa da caixa do nó.
fn seen_by_parent(mut o: LayoutOutput) -> LayoutOutput {
    let r = &mut o.scrollable_overflow_rect;
    (r.left, r.top) = (r.left.min(0.0), r.top.min(0.0));
    (r.right, r.bottom) = (r.right.max(o.size.width), r.bottom.max(o.size.height));
    o
}

impl<V> TraversePartialTree for Pass<'_, V> {
    type ChildIter<'b>
        = std::iter::Copied<std::slice::Iter<'b, NodeId>>
    where
        Self: 'b;

    fn child_ids(&self, id: NodeId) -> Self::ChildIter<'_> {
        self.tree.kids[self.tree.kids(id.into())].iter().copied()
    }

    fn child_count(&self, id: NodeId) -> usize {
        self.tree.kids(id.into()).len()
    }

    fn get_child_id(&self, id: NodeId, index: usize) -> NodeId {
        self.tree.kids[self.tree.kids(id.into()).start + index]
    }
}

impl<V> LayoutPartialTree for Pass<'_, V> {
    type CoreContainerStyle<'b>
        = &'b Style
    where
        Self: 'b;
    type CustomIdent = String;

    fn get_core_container_style(&self, id: NodeId) -> &Style {
        self.tree.style(id.into())
    }

    fn set_unrounded_layout(&mut self, id: NodeId, layout: &Layout) {
        self.tree.slots[usize::from(id)].layout = *layout;
    }

    fn compute_child_layout(&mut self, id: NodeId, input: LayoutInput) -> LayoutOutput {
        if input.run_mode == RunMode::PerformHiddenLayout {
            return compute_hidden_layout(self, id);
        }
        compute_cached_layout(self, id, input, |pass, id, input| {
            pass.tree.computed += 1;
            let i = usize::from(id);
            let mut output = if pass.tree.style(i).display == Display::None {
                compute_hidden_layout(pass, id)
            } else if pass.child_count(id) > 0 {
                compute_flexbox_layout(pass, id, input)
            } else {
                let (node, cache, measurer) = (&pass.nodes[i], &mut *pass.cache, &mut *pass.measurer);
                compute_leaf_layout(input, &pass.tree.slots[i].style, |_, _| 0.0, |known, avail| match node.kind {
                    NodeKind::Div => Size::ZERO,
                    _ => measure_leaf(node, known, avail, cache, measurer),
                })
            };
            if input.run_mode == RunMode::PerformLayout {
                compute_oof_layout(pass, id, &mut output);
            }
            output
        })
    }
}

impl<V> CacheTree for Pass<'_, V> {
    fn cache_get(&mut self, id: NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        self.tree.slots[usize::from(id)].answers.get(input)
    }

    fn cache_store(&mut self, id: NodeId, input: &LayoutInput, output: LayoutOutput) {
        // O taffy faz layouts provisórios só para achar a linha de base (`items_baseline`), às vezes
        // no meio de uma medida. Os filhos ficam com o provisório: o layout guardado dos ancestrais
        // já não descreve o que está escrito e tem de ser refeito.
        if self.tree.slots[usize::from(id)].answers.store(input, output) {
            let mut at = self.nodes[usize::from(id)].parent;
            while at != NO_PARENT && self.tree.replaying != Some(at) && self.tree.slots[at as usize].answers.drop_layout() {
                at = self.nodes[at as usize].parent;
            }
        }
    }

    fn cache_clear(&mut self, id: NodeId) {
        self.tree.slots[usize::from(id)].answers.clear();
    }
}

impl<V> LayoutContainingBlock for Pass<'_, V> {
    type OofItemStyle<'b>
        = &'b Style
    where
        Self: 'b;

    fn get_oof_item_style(&self, id: NodeId) -> &Style {
        self.tree.style(id.into())
    }

    // A lista de filhos "içados" só serve ao arredondamento, que não usamos.
    fn clear_hoisted_children(&mut self, _: NodeId) {}
    fn add_hoisted_children(&mut self, _: NodeId, _: &[NodeId]) {}
}

impl<V> LayoutFlexboxContainer for Pass<'_, V> {
    type FlexboxContainerStyle<'b>
        = &'b Style
    where
        Self: 'b;
    type FlexboxItemStyle<'b>
        = &'b Style
    where
        Self: 'b;

    fn get_flexbox_container_style(&self, id: NodeId) -> &Style {
        self.tree.style(id.into())
    }

    fn get_flexbox_child_style(&self, id: NodeId) -> &Style {
        self.tree.style(id.into())
    }
}
