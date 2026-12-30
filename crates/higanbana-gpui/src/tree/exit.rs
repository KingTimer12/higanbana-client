//! Overlay que sai de cena com a última aparência. O app costuma zerar o estado ao fechar um
//! diálogo; sem isto o quadro seguinte já o desenharia vazio enquanto some. Elementos não se
//! clonam (têm closures), mas os nós do frame anterior são da árvore: ela os põe no lugar do
//! conteúdo novo, sem nenhum handler.
use super::memo::Salvage;
use super::node::{Node, OverlayRoot, NO_PARENT};
use crate::element::ElementId;
use std::ops::Range;

/// Nós de um overlay do frame anterior; `base` é o índice que a raiz tinha.
pub(crate) struct Previous<V> {
    pub base: usize,
    pub nodes: Vec<Node<V>>,
}

/// Overlays do frame anterior que sabem sair (`Overlay::exit`) e onde estão os nós deles.
pub(crate) fn panels<V>(overlays: &[OverlayRoot<V>], old: &Salvage<V>) -> Vec<(ElementId, Range<usize>)> {
    overlays.iter().filter_map(|o| Some((o.spec.exit?.key, o.root as usize..old.end_of(o.root as usize)))).collect()
}

/// O overlay recém-achatado `out[root..]` está saindo: volta ao conteúdo do frame anterior (se
/// havia), com a opacidade e a escala do painel novo, e fica inerte.
pub(crate) fn leave<V>(out: &mut Vec<Node<V>>, root: usize, key: ElementId, before: Option<Previous<V>>) {
    if let Some(old) = before {
        let motion = out[root..].iter().find(|n| n.id == Some(key)).map(|n| (n.style.opacity, n.style.scale));
        out.truncate(root);
        out.extend(old.nodes);
        for n in &mut out[root..] {
            rebase(n, old.base, root);
            n.paint_scale = 1.0;
            if n.id == Some(key) && let Some(at) = motion {
                (n.style.opacity, n.style.scale) = at;
                if let Some(base) = n.motion.as_mut().and_then(|m| m.base.as_mut()) {
                    (base.opacity, base.scale) = at;
                }
            }
        }
    }
    out[root..].iter_mut().for_each(silence);
}

/// Índices do nó quando a subárvore dele muda de `from` para `to`.
fn rebase<V>(n: &mut Node<V>, from: usize, to: usize) {
    if n.parent != NO_PARENT {
        n.parent = (n.parent as usize - from + to) as u32;
    }
    n.end = (n.end as usize - from + to) as u32;
}

/// Só aparência: sem clique, foco, teclado, hover, cursor nem sinais (o app costuma zerá-los junto). O painel continua atingível pelo
/// ponteiro, então um segundo clique no botão não cai no que está atrás.
fn silence<V>(n: &mut Node<V>) {
    if let Some(f) = n.interact.take().filter(|_| n.disabled).and_then(|x| x.disabled_style) {
        n.style = f(std::mem::take(&mut n.style));
    }
    n.hover = None;
    n.on_click = None;
    if let Some(m) = n.motion.as_mut().filter(|m| !m.binds.is_empty()) {
        m.binds.clear();
        (m.base, m.seen) = (Some(Box::new(n.style.clone())), 0);
    }
    n.style.cursor = Default::default();
    n.style.window_hit = None;
}
