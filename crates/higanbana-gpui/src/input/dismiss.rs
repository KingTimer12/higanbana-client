//! Fechar overlays: clique fora (exceto na âncora) e Escape não tratado.
use crate::cx::EventCx;
use crate::element::Anchor;
use crate::geometry::Point;
use crate::tree::Tree;

impl<V> Tree<V> {
    /// Overlay do topo que sabe se fechar (e recebe entrada: no/acima do modal do topo).
    fn dismissable_top(&self) -> Option<usize> {
        self.overlays.iter().rposition(|o| o.spec.on_dismiss.is_some() && o.root as usize >= self.barrier)
    }

    /// Botão desceu em `p`: se fora do overlay dispensável do topo, chama `on_dismiss`.
    /// Devolve `true` se o clique deve ser engolido (overlay modal).
    pub(crate) fn dismiss_outside(&mut self, p: Point, view: &mut V, cx: &mut EventCx) -> bool {
        let Some(k) = self.dismissable_top() else { return false };
        let o = &self.overlays[k];
        let root = o.root as usize;
        let end = self.nodes[root].end as usize;
        let hit = self.hit_test(p);
        let inside = hit.is_some_and(|i| (root..end).contains(&i)) || self.in_group(k, hit);
        let on_anchor = match o.spec.anchor {
            Anchor::Element { id, .. } => self.find(id).is_some_and(|a| self.nodes[a].rect.contains(p)),
            _ => false,
        };
        if inside || on_anchor {
            return false;
        }
        if let Some(h) = &o.spec.on_dismiss {
            h(view, cx);
        }
        o.spec.modal
    }

    /// O nó `hit` está em outro overlay do mesmo `group` do overlay `k`.
    fn in_group(&self, k: usize, hit: Option<usize>) -> bool {
        let (Some(g), Some(i)) = (self.overlays[k].spec.group, hit) else { return false };
        self.overlays.iter().any(|o| o.spec.group == Some(g) && (o.root as usize..self.nodes[o.root as usize].end as usize).contains(&i))
    }

    /// Escape: fecha o overlay dispensável do topo. `true` se havia um.
    pub(crate) fn dismiss_top(&mut self, view: &mut V, cx: &mut EventCx) -> bool {
        let Some(k) = self.dismissable_top() else { return false };
        if let Some(h) = &self.overlays[k].spec.on_dismiss {
            h(view, cx);
        }
        true
    }
}
