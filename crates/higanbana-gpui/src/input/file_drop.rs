//! Arquivos arrastados do SO (Explorer/Finder) sobre a janela. O app recebe
//! `Event::FileHover`/`FileDrop`/`FileLeave`; a árvore guarda o arrasto em curso (para o
//! destaque via `RenderCx::file_drag`) e entrega a soltura ao `on_file_drop` mais interno
//! sob o ponto.
use crate::cx::EventCx;
use crate::element::ElementId;
use crate::geometry::{point, Point, Rect};
use crate::tree::Tree;
use std::path::PathBuf;

pub type FileDropHandler<V> = Box<dyn Fn(&mut V, &FileDropEvent, &mut EventCx)>;

/// Soltura de arquivos num elemento com `on_file_drop`.
#[derive(Debug, Clone, PartialEq)]
pub struct FileDropEvent {
    pub paths: Vec<PathBuf>,
    /// Pixels lógicos da janela.
    pub position: Point,
    /// Relativa ao canto superior esquerdo de `bounds`.
    pub local: Point,
    /// Caixa do alvo.
    pub bounds: Rect,
}

/// Arrasto de arquivos do SO em curso, visto pelo render (`RenderCx::file_drag`).
#[derive(Debug, Clone, PartialEq)]
pub struct FileDragInfo {
    pub paths: Vec<PathBuf>,
    /// Posição atual do ponteiro.
    pub position: Point,
    /// Alvo com `on_file_drop` sob o ponteiro (o mais interno), se tiver `.id`.
    pub over: Option<ElementId>,
    /// Caixa desse alvo (há alvo mesmo sem id).
    pub over_bounds: Option<Rect>,
}

impl<V> Tree<V> {
    /// Alvo de arquivos mais interno sob `p`.
    fn file_target_at(&self, p: Point) -> Option<usize> {
        let hit = self.hit_test(p)?;
        self.nearest(hit, |n| !n.disabled && n.interact.as_ref().is_some_and(|x| x.on_file_drop.is_some()))
    }

    /// Arquivos sobre a janela em `p`. `true` se o alvo sob o ponteiro mudou (ou o arrasto
    /// começou): vale reconstruir para o destaque.
    pub(crate) fn file_hover(&mut self, p: Point, paths: Vec<PathBuf>) -> bool {
        let before = self.file_drag.as_ref().map(|d| self.file_target_at(d.1));
        let now = self.file_target_at(p);
        self.file_drag = Some((paths, p));
        before != Some(now)
    }

    /// O arrasto saiu da janela ou foi cancelado. `true` se havia arrasto.
    pub(crate) fn file_leave(&mut self) -> bool {
        self.file_drag.take().is_some()
    }

    /// Soltura em `p`: chama o `on_file_drop` mais interno sob o ponto. `true` se algum
    /// alvo recebeu.
    pub(crate) fn file_drop(&mut self, p: Point, paths: Vec<PathBuf>, view: &mut V, cx: &mut EventCx) -> bool {
        self.file_drag = None;
        let Some(t) = self.file_target_at(p) else { return false };
        let n = &self.nodes[t];
        let ev = FileDropEvent { paths, position: p, local: point(p.x - n.rect.origin.x, p.y - n.rect.origin.y), bounds: n.rect };
        if let Some(h) = n.interact.as_ref().and_then(|x| x.on_file_drop.as_ref()) {
            h(view, &ev, cx);
        }
        cx.notify();
        true
    }

    /// Arrasto de arquivos em curso, para o render.
    pub fn file_drag_info(&self) -> Option<FileDragInfo> {
        let (paths, p) = self.file_drag.as_ref()?;
        let over = self.file_target_at(*p);
        Some(FileDragInfo {
            paths: paths.clone(),
            position: *p,
            over: over.and_then(|i| self.nodes[i].id),
            over_bounds: over.map(|i| self.nodes[i].rect),
        })
    }
}
