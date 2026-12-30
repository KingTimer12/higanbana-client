//! Seleção arrastada para fora de um editor de código com o mouse parado: o sistema não manda
//! mais eventos, então o laço repete o último movimento e o editor continua rolando.
use crate::geometry::Point;
use crate::tree::node::NodeKind;
use crate::tree::Tree;
use std::time::{Duration, Instant};

/// Cada repetição anda até a linha sob o mouse: longe da borda, rola mais rápido.
const TICK: Duration = Duration::from_millis(40);

impl<V> Tree<V> {
    /// Ponto do mouse, se ele está arrastando a seleção de um editor de código fora dele.
    fn dragged_outside(&self) -> Option<Point> {
        let p = self.mouse.filter(|_| self.button_down)?;
        let n = &self.nodes[self.captured.and_then(|k| self.resolve(k))?];
        (matches!(n.kind, NodeKind::Code(_)) && !n.content.intersect(&n.clip).contains(p)).then_some(p)
    }
}

/// Quando repetir o movimento. `None` = nada sendo arrastado para fora.
#[derive(Debug, Default)]
pub(crate) struct DragRepeat(Option<Instant>);

impl DragRepeat {
    pub fn deadline(&self) -> Option<Instant> {
        self.0
    }

    /// Chamar a cada volta do laço: agenda, cancela ou devolve o ponto a repetir agora.
    pub fn poll<V>(&mut self, tree: &Tree<V>, now: Instant) -> Option<Point> {
        let p = tree.dragged_outside();
        let due = p.is_some() && self.0.is_some_and(|t| t <= now);
        self.0 = p.map(|_| self.0.filter(|_| !due).unwrap_or(now + TICK));
        p.filter(|_| due)
    }
}
