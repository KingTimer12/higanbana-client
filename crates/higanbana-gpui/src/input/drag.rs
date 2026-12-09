//! Arrastar e soltar entre elementos: a fonte (`draggable`) vira sessão depois de 4 px,
//! o alvo (`drop_target`) aceita ou não o payload, Esc cancela e soltar fora também.
//! Sem arraste em curso nada disto roda: o custo é um `Option` no `mouse_down`.
use crate::cx::EventCx;
use crate::element::ElementId;
use crate::geometry::{point, Point, Rect};
use crate::tree::{NodeKey, Tree};
use std::any::Any;
use std::rc::Rc;

/// Distância (px lógicos) que o mouse anda com o botão segurado antes de virar arraste.
/// Abaixo disto o clique continua valendo.
pub const DRAG_THRESHOLD: f32 = 4.0;

/// Conteúdo arrastado. Genérico de propósito: um item da view, uma lista de arquivos do SO...
pub type DragPayload = Rc<dyn Any>;
/// Gera o payload a partir da view quando o arraste começa.
pub type DragStartHandler<V> = Box<dyn Fn(&V) -> DragPayload>;
/// Fim do arraste na fonte; `true` = cancelado (Esc ou soltou fora de um alvo).
pub type DragEndHandler<V> = Box<dyn Fn(&mut V, bool, &mut EventCx)>;
/// O alvo aceita este payload?
pub type DropAccept = Box<dyn Fn(&dyn Any) -> bool>;
pub type DropHandler<V> = Box<dyn Fn(&mut V, &DropEvent, &mut EventCx)>;

/// Soltura num alvo que aceitou o payload.
#[derive(Clone)]
pub struct DropEvent {
    pub payload: DragPayload,
    /// Id da fonte (se ela tem `.id`).
    pub source: Option<ElementId>,
    /// Pixels lógicos da janela.
    pub position: Point,
    /// Relativa ao canto superior esquerdo de `bounds`.
    pub local: Point,
    /// Caixa do alvo.
    pub bounds: Rect,
}

impl DropEvent {
    /// O payload como `T`, se for desse tipo.
    pub fn payload<T: 'static>(&self) -> Option<&T> {
        self.payload.downcast_ref()
    }

    /// Posição 0..1 dentro do alvo (x, y). Para antes/dentro/depois use `fraction().y` em terços.
    pub fn fraction(&self) -> Point {
        fraction(self.local, self.bounds)
    }
}

/// Arraste em curso visto pelo render (`RenderCx::drag`): desenhar o preview e destacar o alvo.
#[derive(Clone)]
pub struct DragInfo {
    pub payload: DragPayload,
    pub source: Option<ElementId>,
    /// Onde o botão desceu.
    pub start: Point,
    /// Posição atual do mouse.
    pub position: Point,
    /// Alvo que aceita o payload sob o mouse (o mais interno), se tiver `.id`.
    pub over: Option<ElementId>,
    /// Caixa do alvo sob o mouse (há alvo mesmo sem id).
    pub over_bounds: Option<Rect>,
}

impl DragInfo {
    pub fn payload<T: 'static>(&self) -> Option<&T> {
        self.payload.downcast_ref()
    }

    /// Posição 0..1 dentro do alvo sob o mouse.
    pub fn fraction(&self) -> Option<Point> {
        self.over_bounds.map(|b| fraction(point(self.position.x - b.origin.x, self.position.y - b.origin.y), b))
    }
}

fn fraction(local: Point, b: Rect) -> Point {
    let f = |v: f32, len: f32| if len <= 0.0 { 0.0 } else { (v / len).clamp(0.0, 1.0) };
    point(f(local.x, b.size.width), f(local.y, b.size.height))
}

/// Estado da sessão: pendente (botão desceu numa fonte) ou ativa (passou do limiar).
pub(crate) enum DragSession {
    Pending { source: NodeKey, start: Point },
    Active { source: NodeKey, source_id: Option<ElementId>, payload: DragPayload, start: Point, current: Point, over: Option<NodeKey> },
}

impl<V> Tree<V> {
    /// `mouse_down` esquerdo: se há uma fonte de arraste sob `hit`, arma a sessão pendente.
    pub(crate) fn drag_arm(&mut self, hit: Option<usize>, p: Point) {
        self.drag = hit
            .and_then(|i| self.nearest(i, |n| !n.disabled && n.interact.as_ref().is_some_and(|x| x.drag_source.is_some())))
            .map(|i| DragSession::Pending { source: self.key_of(i), start: p });
    }

    /// Movimento com sessão armada. `true` se o arraste consumiu o evento (o
    /// `on_mouse_move` normal não roda); pede reconstrução para o preview.
    pub(crate) fn drag_move(&mut self, p: Point, view: &mut V, cx: &mut EventCx) -> bool {
        match &mut self.drag {
            None => false,
            Some(DragSession::Pending { source, start }) => {
                if !self.button_down {
                    self.drag = None;
                    return false;
                }
                if (p.x - start.x).hypot(p.y - start.y) < DRAG_THRESHOLD {
                    return false;
                }
                let (source, start) = (*source, *start);
                let Some(i) = self.resolve(source) else {
                    self.drag = None;
                    return false;
                };
                let Some(make) = self.nodes[i].interact.as_ref().and_then(|x| x.drag_source.as_ref()) else {
                    self.drag = None;
                    return false;
                };
                let payload = make(view);
                // Virou arraste: nada de clique nem captura da fonte.
                self.pressed = None;
                self.captured = None;
                self.drag = Some(DragSession::Active { source, source_id: self.nodes[i].id, payload, start, current: p, over: None });
                self.drag_update(p);
                cx.notify();
                true
            }
            Some(DragSession::Active { .. }) => {
                self.drag_update(p);
                cx.notify();
                true
            }
        }
    }

    /// Atualiza a posição e o alvo sob o mouse.
    fn drag_update(&mut self, p: Point) {
        let over = match &self.drag {
            Some(DragSession::Active { payload, .. }) => self.drop_target_at(p, payload.as_ref()).map(|i| self.key_of(i)),
            _ => None,
        };
        if let Some(DragSession::Active { current, over: o, .. }) = &mut self.drag {
            *current = p;
            *o = over;
        }
    }

    /// Alvo mais interno sob `p` que aceita o payload da sessão ativa.
    fn drop_target_at(&self, p: Point, payload: &dyn Any) -> Option<usize> {
        let hit = self.hit_test(p)?;
        self.nearest(hit, |n| !n.disabled && n.interact.as_ref().and_then(|x| x.drop_target.as_ref()).is_some_and(|(accept, _)| accept(payload)))
    }

    /// Botão subiu com sessão ativa: solta no alvo (ou cancela) e avisa a fonte.
    /// `true` se havia arraste ativo (o resto do `mouse_up` não roda).
    pub(crate) fn drag_release(&mut self, p: Point, view: &mut V, cx: &mut EventCx) -> bool {
        match self.drag.take() {
            Some(DragSession::Active { source, source_id, payload, .. }) => {
                let target = self.drop_target_at(p, payload.as_ref());
                if let Some(t) = target {
                    let n = &self.nodes[t];
                    let ev = DropEvent { payload, source: source_id, position: p, local: point(p.x - n.rect.origin.x, p.y - n.rect.origin.y), bounds: n.rect };
                    if let Some((_, h)) = n.interact.as_ref().and_then(|x| x.drop_target.as_ref()) {
                        h(view, &ev, cx);
                    }
                }
                self.drag_end(source, target.is_none(), view, cx);
                true
            }
            _ => false,
        }
    }

    /// Esc durante o arraste: cancela. `true` se havia arraste ativo.
    pub(crate) fn drag_cancel(&mut self, view: &mut V, cx: &mut EventCx) -> bool {
        match self.drag.take() {
            Some(DragSession::Active { source, .. }) => {
                self.drag_end(source, true, view, cx);
                true
            }
            other => {
                self.drag = other;
                false
            }
        }
    }

    fn drag_end(&mut self, source: NodeKey, cancelled: bool, view: &mut V, cx: &mut EventCx) {
        self.pressed = None;
        if let Some(h) = self.resolve(source).and_then(|i| self.nodes[i].interact.as_ref()).and_then(|x| x.on_drag_end.as_ref()) {
            h(view, cancelled, cx);
        }
        cx.notify();
    }

    /// Arraste em curso (passou do limiar), para o render.
    pub fn drag_info(&self) -> Option<DragInfo> {
        let Some(DragSession::Active { payload, source_id, start, current, over, .. }) = &self.drag else { return None };
        let over = over.and_then(|k| self.resolve(k));
        Some(DragInfo {
            payload: payload.clone(),
            source: *source_id,
            start: *start,
            position: *current,
            over: over.and_then(|i| self.nodes[i].id),
            over_bounds: over.map(|i| self.nodes[i].rect),
        })
    }

    /// Há um arraste de elemento ativo?
    pub fn is_dragging(&self) -> bool {
        matches!(self.drag, Some(DragSession::Active { .. }))
    }
}
