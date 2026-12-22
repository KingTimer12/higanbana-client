//! Overlay que sai de cena com a última aparência. O app costuma zerar o estado ao fechar um
//! diálogo; sem isto o quadro seguinte já o desenharia vazio enquanto some. Elementos não se
//! clonam (têm closures), mas os nós do frame anterior são da árvore: ela os põe no lugar do
//! conteúdo novo, sem nenhum handler.
use super::node::{Node, NO_PARENT};
use super::Tree;
use crate::element::ElementId;

/// Nós de um overlay do frame anterior; `base` é o índice que a raiz tinha.
pub(crate) struct Previous<V> {
    key: ElementId,
    base: usize,
    nodes: Vec<Node<V>>,
}

impl<V> Tree<V> {
    /// Antes de trocar os nós: separa os dos overlays que sabem sair (`Overlay::exit`). Sem
    /// diálogo na tela não faz nada.
    pub(crate) fn take_previous(&mut self) -> Vec<Previous<V>> {
        let mut out = Vec::new();
        // Do último para o primeiro: tirar um não muda o índice dos que faltam.
        for o in self.overlays.iter().rev() {
            let Some(x) = o.spec.exit else { continue };
            let base = o.root as usize;
            let end = self.nodes[base].end as usize;
            out.push(Previous { key: x.key, base, nodes: self.nodes.drain(base..end).collect() });
        }
        out
    }

    /// Depois de achatar: os overlays saindo voltam ao conteúdo do frame anterior (se havia) e
    /// ficam inertes.
    pub(crate) fn keep_leaving(&mut self, mut previous: Vec<Previous<V>>) {
        for k in 0..self.overlays.len() {
            let Some(x) = self.overlays[k].spec.exit.filter(|x| x.leaving) else { continue };
            if let Some(i) = previous.iter().position(|p| p.key == x.key) {
                self.replace_overlay(k, previous.swap_remove(i));
            }
            let root = self.overlays[k].root as usize;
            let end = self.nodes[root].end as usize;
            self.nodes[root..end].iter_mut().for_each(silence);
        }
    }

    /// Troca os nós do overlay `k` pelos de `old`, com a opacidade e a escala do painel novo.
    fn replace_overlay(&mut self, k: usize, mut old: Previous<V>) {
        let root = self.overlays[k].root as usize;
        let end = self.nodes[root].end as usize;
        let panel = |n: &&Node<V>| n.id == Some(old.key);
        let motion = self.nodes[root..end].iter().find(panel).map(|n| (n.style.opacity, n.style.scale));
        let new_end = root + old.nodes.len();
        for n in &mut old.nodes {
            rebase(n, old.base, root);
            if n.id == Some(old.key) && let Some((opacity, scale)) = motion {
                (n.style.opacity, n.style.scale) = (opacity, scale);
            }
        }
        self.nodes.splice(root..end, old.nodes);
        for n in &mut self.nodes[new_end..] {
            rebase(n, end, new_end);
        }
        for o in &mut self.overlays[k + 1..] {
            o.root = (o.root as usize - end + new_end) as u32;
        }
    }
}

/// Índices do nó quando a subárvore dele muda de `from` para `to`.
fn rebase<V>(n: &mut Node<V>, from: usize, to: usize) {
    if n.parent != NO_PARENT {
        n.parent = (n.parent as usize - from + to) as u32;
    }
    n.end = (n.end as usize - from + to) as u32;
}

/// Só aparência: sem clique, foco, teclado, hover nem cursor. O painel continua atingível pelo
/// ponteiro, então um segundo clique no botão não cai no que está atrás.
fn silence<V>(n: &mut Node<V>) {
    if let Some(f) = n.interact.take().filter(|_| n.disabled).and_then(|x| x.disabled_style) {
        n.style = f(std::mem::take(&mut n.style));
    }
    n.hover = None;
    n.on_click = None;
    n.style.cursor = Default::default();
    n.style.window_hit = None;
}
