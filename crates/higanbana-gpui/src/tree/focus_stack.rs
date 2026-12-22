//! Foco dos overlays: `autofocus` ao aparecer e devolução do foco quando um modal fecha.
use crate::element::ElementId;
use crate::tree::Tree;

/// Overlay ativo visto na reconstrução anterior.
pub(crate) struct Entry {
    /// Identidade entre frames: o painel de um overlay com `exit` (o `autofocus` dele pode mudar
    /// enquanto aberto), o `autofocus` ou o id da raiz do conteúdo.
    key: ElementId,
    modal: bool,
    /// Foco quando o modal abriu (devolvido ao fechar).
    prev: Option<ElementId>,
    seen: bool,
}

impl<V> Tree<V> {
    /// Chave do overlay `k`, se ele está ativo (modal ou com autofocus).
    fn active_key(&self, k: usize) -> Option<(ElementId, bool)> {
        let o = &self.overlays[k];
        let modal = o.spec.modal;
        if !modal && o.spec.autofocus.is_none() {
            return None;
        }
        o.spec.exit.map(|x| x.key).or(o.spec.autofocus).or(self.nodes[o.root as usize].id).map(|key| (key, modal))
    }

    /// Compara os overlays ativos com os do frame anterior: foca os novos e devolve
    /// o foco dos modais que sumiram (do topo para baixo). Sem overlays, não faz nada.
    pub(crate) fn sync_overlay_focus(&mut self) {
        if self.overlays.is_empty() && self.overlay_focus.is_empty() {
            return;
        }
        for e in &mut self.overlay_focus {
            e.seen = false;
        }
        for k in 0..self.overlays.len() {
            let Some((key, modal)) = self.active_key(k) else { continue };
            if let Some(e) = self.overlay_focus.iter_mut().find(|e| e.key == key && e.modal == modal) {
                e.seen = true;
                continue;
            }
            let prev = self.focused;
            if let Some(id) = self.overlays[k].spec.autofocus {
                // Mantém a origem (teclado/mouse) do foco atual para o anel.
                self.focused = Some(id);
                self.focus_moved |= prev != self.focused;
            }
            self.overlay_focus.push(Entry { key, modal, prev, seen: true });
        }
        // Fechados: do mais recente para o mais antigo (aninhados devolvem em ordem).
        let mut i = self.overlay_focus.len();
        while i > 0 {
            i -= 1;
            if self.overlay_focus[i].seen {
                continue;
            }
            let e = self.overlay_focus.remove(i);
            let lost = self.focused.is_none_or(|f| f == e.key || self.find(f).is_none() || self.in_closing(f, e.key));
            if e.modal && lost && self.focused != e.prev {
                self.focused = e.prev;
                self.focus_moved = true;
            }
        }
    }

    /// `focused` está dentro do mesmo overlay que `key` (o que está saindo e ainda anima)?
    /// Cobre o foco num campo do modal que fecha, não só no seu `autofocus`.
    fn in_closing(&self, focused: ElementId, key: ElementId) -> bool {
        let (Some(f), Some(k)) = (self.find(focused), self.find(key)) else { return false };
        self.overlays.iter().any(|o| {
            let r = o.root as usize..self.nodes[o.root as usize].end as usize;
            r.contains(&f) && r.contains(&k)
        })
    }

    /// A última reconstrução mudou o foco (e zera o aviso).
    pub(crate) fn take_focus_moved(&mut self) -> bool {
        std::mem::take(&mut self.focus_moved)
    }
}
