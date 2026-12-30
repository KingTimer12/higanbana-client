//! Subárvores reaproveitadas entre reconstruções (`RenderCx::memo`): os nós já montados mudam
//! de lugar em vez de a view descrevê-los de novo.
use super::node::{Node, NO_PARENT};
use crate::cx::Read;
use crate::element::ElementId;
use crate::hash::FastMap;
use std::mem::ManuallyDrop;
use std::ops::Range;
use std::rc::Rc;

/// Onde está, na árvore atual, a subárvore de um memo e do que ela depende.
#[derive(Clone)]
pub(crate) struct MemoEntry {
    pub key: u64,
    pub reads: Rc<[Read]>,
    pub start: u32,
    pub end: u32,
    /// Memos dentro deste (voltam para a tabela quando ele é reaproveitado).
    pub nested: Rc<[ElementId]>,
}

pub(crate) type MemoTable = FastMap<ElementId, MemoEntry>;

/// O que `RenderCx::memo` manda para a árvore.
pub(crate) struct MemoSpec {
    pub id: ElementId,
    pub key: u64,
    pub plan: Plan,
}

pub(crate) enum Plan {
    /// Nada mudou: usa os nós da reconstrução anterior.
    Reuse,
    /// Montada agora; guarda com o que foi lido.
    Keep(Rc<[Read]>),
    /// Montada agora e sem como reaproveitar (anima, usa o relógio...).
    Once,
}

/// Trecho da árvore nova que é igual a um da anterior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Kept {
    pub new: u32,
    pub old: u32,
    pub len: u32,
}

/// Nós da árvore anterior: tira trechos inteiros; o que sobrar é solto no fim.
pub(crate) struct Salvage<V> {
    nodes: Vec<ManuallyDrop<Node<V>>>,
    /// Trechos já tirados, sem sobreposição.
    taken: Vec<Range<usize>>,
}

impl<V> Salvage<V> {
    pub fn new(nodes: Vec<Node<V>>) -> Self {
        let mut nodes = ManuallyDrop::new(nodes);
        let (ptr, len, cap) = (nodes.as_mut_ptr(), nodes.len(), nodes.capacity());
        // SAFETY: `ManuallyDrop<T>` é `repr(transparent)`; o Vec original não é solto.
        let nodes = unsafe { Vec::from_raw_parts(ptr.cast(), len, cap) };
        Salvage { nodes, taken: Vec::new() }
    }

    /// Move os nós de `range` para o fim de `out`. `false` (sem mover nada) se o trecho não
    /// existe ou já saiu.
    pub fn take(&mut self, range: Range<usize>, out: &mut Vec<Node<V>>) -> bool {
        let overlaps = |r: &Range<usize>| r.start < range.end && range.start < r.end;
        if range.is_empty() || range.end > self.nodes.len() || self.taken.iter().any(overlaps) {
            return false;
        }
        out.reserve(range.len());
        self.taken.push(range.clone());
        for n in &mut self.nodes[range] {
            // SAFETY: cada trecho sai uma vez só (conferido acima) e `finish` pula os `taken`.
            out.push(unsafe { ManuallyDrop::take(n) });
        }
        true
    }

    /// Fim da subárvore de `i` na árvore anterior.
    pub fn end_of(&self, i: usize) -> usize {
        self.nodes[i].end as usize
    }

    /// Solta o que ninguém tirou e devolve a memória vazia para a próxima reconstrução.
    pub fn finish(mut self) -> Vec<Node<V>> {
        self.drop_rest();
        let mut nodes = ManuallyDrop::new(std::mem::take(&mut self.nodes));
        // SAFETY: mesma representação de `new`; comprimento zero, nada é lido.
        unsafe { Vec::from_raw_parts(nodes.as_mut_ptr().cast(), 0, nodes.capacity()) }
    }

    fn drop_rest(&mut self) {
        let mut taken = std::mem::take(&mut self.taken);
        taken.sort_by_key(|r| r.start);
        let mut at = 0;
        let len = self.nodes.len();
        for r in taken.into_iter().chain(std::iter::once(len..len)) {
            for n in &mut self.nodes[at..r.start] {
                // SAFETY: fora dos trechos tirados o nó ainda é nosso; `nodes` é esvaziado depois.
                unsafe { ManuallyDrop::drop(n) };
            }
            at = r.end;
        }
        self.nodes.clear();
    }
}

impl<V> Drop for Salvage<V> {
    fn drop(&mut self) {
        self.drop_rest();
    }
}

/// Estado dos memos durante um achatamento.
pub(crate) struct MemoPass<V> {
    pub old: Salvage<V>,
    pub old_table: Rc<MemoTable>,
    pub table: MemoTable,
    pub kept: Vec<Kept>,
    /// Ids na ordem em que entraram na tabela (para achar os aninhados).
    order: Vec<ElementId>,
    /// Overlays da árvore anterior que sabem sair (`Overlay::exit`): painel e nós.
    pub panels: Vec<(ElementId, Range<usize>)>,
    /// Um overlay saindo levou os nós dele, com os memos que houvesse dentro.
    pub left: bool,
}

impl<V> MemoPass<V> {
    pub fn new(old: Vec<Node<V>>, old_table: Rc<MemoTable>) -> Self {
        MemoPass { old: Salvage::new(old), old_table, table: MemoTable::default(), kept: Vec::new(), order: Vec::new(), panels: Vec::new(), left: false }
    }

    /// Marca para `keep`: quantos memos já entraram.
    pub fn mark(&self) -> usize {
        self.order.len()
    }

    /// Guarda a subárvore `start..end` recém-montada; `mark` foi tirado antes dela.
    pub fn keep(&mut self, spec: &MemoSpec, reads: Rc<[Read]>, start: usize, end: usize, mark: usize) {
        let nested = self.order[mark..].into();
        self.order.push(spec.id);
        self.table.insert(spec.id, MemoEntry { key: spec.key, reads, start: start as u32, end: end as u32, nested });
    }

    /// Leva os nós que o overlay do painel `key` tinha. `None` = não existia, ou um memo de dentro
    /// dele já foi para outro lugar.
    pub fn take_panel(&mut self, key: ElementId) -> Option<super::exit::Previous<V>> {
        let (_, range) = self.panels.iter().find(|(k, _)| *k == key)?.clone();
        let (base, mut nodes) = (range.start, Vec::new());
        self.old.take(range, &mut nodes).then(|| {
            self.left = true;
            super::exit::Previous { base, nodes }
        })
    }

    /// Os nós de `from` em diante vão mudar por fora: nada deles pode ser reaproveitado, nem o
    /// layout agora nem os memos (desde `mark`) depois.
    pub fn forget(&mut self, mark: usize, from: usize) {
        for id in self.order.drain(mark..) {
            self.table.remove(&id);
        }
        self.kept.retain(|k| (k.new as usize) < from);
    }

    /// Traz a subárvore da árvore anterior para o fim de `out`, filha de `parent`.
    pub fn reuse(&mut self, id: ElementId, parent: u32, out: &mut Vec<Node<V>>) -> Option<Range<usize>> {
        let table = self.old_table.clone();
        let e = table.get(&id)?;
        let (start, old) = (out.len(), e.start as usize);
        if !self.old.take(old..e.end as usize, out) {
            return None;
        }
        let shift = |i: u32| (i as usize - old + start) as u32;
        for (k, n) in out[start..].iter_mut().enumerate() {
            n.parent = if k == 0 { parent } else { shift(n.parent) };
            n.end = shift(n.end);
            n.paint_scale = 1.0;
        }
        self.kept.push(Kept { new: start as u32, old: e.start, len: e.end - e.start });
        for (id, e) in e.nested.iter().filter_map(|id| table.get(id).map(|e| (*id, e))).chain(std::iter::once((id, e))) {
            self.order.push(id);
            self.table.insert(id, MemoEntry { start: shift(e.start), end: shift(e.end), ..e.clone() });
        }
        Some(start..out.len())
    }
}

/// Se o texto herdado ou o `disabled` do pai mudou, refaz a herança em `range` e devolve `true`.
pub(crate) fn inherit<V>(nodes: &mut [Node<V>], range: Range<usize>, inherited: &crate::style::TextStyle, disabled: bool) -> bool {
    let own = |n: &Node<V>| match n.motion.as_ref().and_then(|m| m.base.as_ref()) {
        Some(base) => base.text.clone(),
        None => n.style.text.clone(),
    };
    let off = |n: &Node<V>| n.interact.as_ref().is_some_and(|i| i.disabled);
    let first = &nodes[range.start];
    if first.text == inherited.refined(&own(first)) && first.disabled == (disabled || off(first)) {
        return false;
    }
    for i in range.clone() {
        let (text, dis) = if i == range.start || nodes[i].parent == NO_PARENT {
            (inherited.clone(), disabled)
        } else {
            let p = &nodes[nodes[i].parent as usize];
            (p.text.clone(), p.disabled)
        };
        let n = &mut nodes[i];
        n.text = text.refined(&own(n));
        n.disabled = dis || off(n);
        // O limite de linhas pode ter saído: o corte antigo não vale mais.
        (n.shown, n.shown_w) = (None, f32::NAN);
    }
    true
}
