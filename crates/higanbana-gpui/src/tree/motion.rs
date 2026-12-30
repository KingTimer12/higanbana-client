//! Passo de movimento antes da pintura: hover com transição, entrada, laço e valores ligados.
use super::{NodeKey, Tree};
use crate::anim::{Animator, Transition};
use crate::element::ElementId;
use crate::geometry::Rect;
use crate::layout::{same_layout, TextMeasurer};
use crate::live::{blend, BindTarget, Motion};
use crate::style::{Length, Position, Style};
use crate::tree::node::{Node, NodeKind, NO_PARENT};
use std::time::{Duration, Instant};

/// Sal das chaves dos tweens (o mesmo elemento pode ter os três).
const HOVER: u64 = 0x686f_7665;
const ENTER: u64 = 0x656e_7465;
const CYCLE: u64 = 0x6379_636c;
const EASE: u64 = 0x6561_7365;

/// O que o passo obriga a refazer antes de pintar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Moved {
    /// Só a pintura.
    Paint,
    /// Um transform mudou: reposicionar (sem taffy).
    Position,
    /// Um valor ligado mudou o layout.
    Layout,
}

/// Resultado de `step_motion`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Step {
    pub moved: Moved,
    /// Quando pintar de novo: já (`ZERO`), depois de um intervalo ou nunca.
    pub next: Option<Duration>,
}

fn sub(id: ElementId, salt: u64) -> ElementId {
    ElementId(id.0.rotate_left(17) ^ salt)
}

impl<V> Tree<V> {
    /// Depois de achatar: lista quem tem movimento e acha os grupos de hover.
    pub(super) fn index_motion(&mut self) {
        self.movers.clear();
        for n in &mut self.nodes {
            n.hover_group = false;
        }
        self.movers.extend(self.nodes.iter().enumerate().filter(|(_, n)| n.motion.is_some()).map(|(i, _)| i as u32));
        for k in 0..self.movers.len() {
            let i = self.movers[k] as usize;
            let Some(id) = self.nodes[i].motion.as_ref().and_then(|m| m.group) else { continue };
            let mut p = self.nodes[i].parent;
            while p != NO_PARENT && self.nodes[p as usize].id != Some(id) {
                p = self.nodes[p as usize].parent;
            }
            let found = (p != NO_PARENT).then_some(p);
            if let Some(p) = found {
                self.nodes[p as usize].hover_group = true;
            }
            if let Some(m) = &mut self.nodes[i].motion {
                m.group_node = found;
            }
        }
    }

    /// O estilo de hover de `i` vale agora? (o próprio nó, ou o grupo dele)
    pub(crate) fn hover_on(&self, i: usize) -> bool {
        let n = &self.nodes[i];
        match n.motion.as_ref() {
            Some(m) if m.group.is_some() => m.group_node.is_some_and(|g| self.is_hovered(g as usize)),
            _ => self.is_hovered(i),
        }
    }

    pub(crate) fn set_reduce_motion(&mut self, on: bool) {
        self.motion.set_reduce_motion(on);
    }

    /// Para quem desenha sem o `App` (benches): avança hover, entradas, laços e valores ligados até
    /// `now`. Devolve quando pintar de novo.
    pub fn advance_motion(&mut self, now: Instant, measurer: &mut dyn TextMeasurer) -> Option<Duration> {
        self.run_motion(now, measurer).next
    }

    /// Avança todos os movimentos até `now` e refaz o layout ou as posições se preciso.
    pub(crate) fn run_motion(&mut self, now: Instant, measurer: &mut dyn TextMeasurer) -> Step {
        let mut resized = std::mem::take(&mut self.resized);
        resized.clear();
        let step = self.step_motion(now, &mut resized);
        match step.moved {
            Moved::Layout => self.relayout_only(self.viewport, Some(&resized), measurer),
            Moved::Position => self.reposition(),
            Moved::Paint => {}
        }
        self.resized = resized;
        step
    }

    /// `resized` recebe os nós que mudaram o layout.
    fn step_motion(&mut self, now: Instant, resized: &mut Vec<u32>) -> Step {
        let mut out = Step { moved: Moved::Paint, next: None };
        if self.movers.is_empty() && self.motion.is_empty() {
            return out;
        }
        self.motion.begin();
        for k in 0..self.movers.len() {
            let i = self.movers[k] as usize;
            let over = !self.nodes[i].disabled && self.hover_on(i);
            let Some(mut m) = self.nodes[i].motion.take() else { continue };
            let id = match self.key_of(i) {
                NodeKey::Id(id) => id,
                NodeKey::Index(i) => ElementId(u64::from(i) ^ 0x9e37_79b9_7f4a_7c15),
            };
            let (moved, next) = self.step_node(i, &mut m, id, over, now);
            self.nodes[i].motion = Some(m);
            out.moved = out.moved.max(moved);
            if moved == Moved::Layout {
                resized.push(i as u32);
            }
            // Fora da área visível o relógio anda, mas ninguém precisa de quadros.
            if next.is_some() && self.may_show(i) {
                out.next = [out.next, next].into_iter().flatten().min();
            }
        }
        self.motion.end();
        out
    }

    /// `i` aparece agora ou pode aparecer pelo próprio movimento: fora do recorte por causa do
    /// `translate`, ou absoluto dentro de um pai visível (barra que entra pela lateral).
    fn may_show(&self, i: usize) -> bool {
        let n = &self.nodes[i];
        let rest = n.rect.translate(-n.style.translate.x, -n.style.translate.y);
        let parent = (n.style.position == Position::Absolute && n.parent != NO_PARENT).then(|| self.nodes[n.parent as usize].rect);
        [Some(n.rect), Some(rest), parent].into_iter().flatten().any(|r| shows(&n.clip, &r))
    }

    fn step_node(&mut self, i: usize, m: &mut Motion, id: ElementId, over: bool, now: Instant) -> (Moved, Option<Duration>) {
        let mut next = None::<Duration>;
        // Primeiro passo do nó: só quem muda o estilo base precisa aplicar.
        let mut dirty = !m.settled && (m.enter.is_some() || m.binds.iter().any(|b| matches!(b.apply, BindTarget::Style(_))));
        let target = if over { 1.0 } else { 0.0 };
        let hover_t = match m.hover {
            Some(t) if self.nodes[i].hover.is_some() => {
                let (v, d) = self.motion.probe(sub(id, HOVER), target, target, t, now);
                merge_next(&mut next, d);
                v
            }
            _ => target,
        };
        dirty |= m.hover.is_some() && hover_t != m.hover_t;
        m.hover_t = hover_t;
        let mut enter = None;
        if let Some((from, t)) = m.enter {
            let (v, d) = self.motion.probe(sub(id, ENTER), 0.0, 1.0, t, now);
            merge_next(&mut next, d);
            // O quadro em que termina ainda precisa pôr o estilo no lugar.
            dirty |= d.is_some();
            m.settled = d.is_none();
            enter = Some((from, v));
        } else {
            m.settled = true;
        }
        let mut cycle = None;
        if let Some((t, _)) = &m.cycle {
            let (v, d) = self.motion.probe(sub(id, CYCLE), 0.0, 1.0, *t, now);
            merge_next(&mut next, d);
            dirty = true;
            cycle = Some(v);
        }
        // As consultas mantêm os tweens vivos: um alvo novo parte do valor mostrado.
        dirty |= m.ease.is_some();
        let versions = m.versions();
        dirty |= versions != m.seen;
        if !dirty {
            return (Moved::Paint, next);
        }
        let text_changed = versions != m.seen && self.rebind_text(i, m);
        m.seen = versions;
        let n = &mut self.nodes[i];
        let mut s = (**m.base.get_or_insert_with(|| Box::new(n.style.clone()))).clone();
        for b in &m.binds {
            if let BindTarget::Style(f) = &b.apply {
                s = f(s);
            }
        }
        if let (Some(t), Some((_, f))) = (cycle, &m.cycle) {
            s = f(s, t);
        }
        if let Some(t) = m.ease {
            merge_next(&mut next, ease(&mut self.motion, id, &mut s, t, now));
        }
        if let Some((from, t)) = enter {
            from.apply(&mut s, t);
        }
        if let (true, Some(f)) = (m.hover.is_some() && hover_t > 0.0, n.hover.as_ref()) {
            let h = blend(&s, f(s.clone()), hover_t, n.text.color);
            (s.translate, s.scale) = (h.translate, h.scale);
        }
        let moved = classify(n, &s, text_changed);
        n.style = s;
        (moved, next)
    }

    fn rebind_text(&mut self, i: usize, m: &Motion) -> bool {
        let NodeKind::Text(s) = &mut self.nodes[i].kind else { return false };
        let mut changed = false;
        for b in &m.binds {
            if let BindTarget::Text(f) = &b.apply {
                let new = f();
                changed |= new != **s;
                *s = new.into();
            }
        }
        self.nodes[i].shown_w = f32::NAN;
        changed
    }
}

/// `r` aparece dentro de `clip`? Tamanho zero conta como um ponto: quem cresce do nada ainda não
/// tem área, mas vai ter.
fn shows(clip: &Rect, r: &Rect) -> bool {
    let empty = |r: &Rect| r.size.width <= 0.0 || r.size.height <= 0.0;
    if !empty(r) || empty(clip) {
        return clip.intersects(r);
    }
    let (c, o) = (clip.origin, r.origin);
    o.x <= c.x + clip.size.width && o.x + r.size.width >= c.x && o.y <= c.y + clip.size.height && o.y + r.size.height >= c.y
}

fn merge_next(next: &mut Option<Duration>, d: Option<Duration>) {
    *next = [*next, d].into_iter().flatten().min();
}

/// Leva as propriedades animáveis de `s` (o alvo) aos valores de agora.
fn ease(a: &mut Animator, id: ElementId, s: &mut Style, t: Transition, now: Instant) -> Option<Duration> {
    let mut next = None;
    let mut key = EASE;
    let mut run = |a: &mut Animator, v: f32, unit: u64| {
        key += 0x100;
        let (x, d) = a.probe(sub(id, key ^ unit), v, v, t, now);
        merge_next(&mut next, d);
        x
    };
    s.opacity = run(a, s.opacity, 0);
    s.scale = run(a, s.scale, 0);
    s.translate.x = run(a, s.translate.x, 0);
    s.translate.y = run(a, s.translate.y, 0);
    for len in [&mut s.width, &mut s.height] {
        *len = match *len {
            Length::Px(v) => Length::Px(run(a, v, 1)),
            Length::Percent(v) => Length::Percent(run(a, v, 2)),
            Length::Auto => Length::Auto,
        };
    }
    if let Some(c) = s.background {
        let (c, d) = a.probe(sub(id, EASE ^ 0xc0), c, c, t, now);
        merge_next(&mut next, d);
        s.background = Some(c);
    }
    next
}

fn classify<V>(n: &Node<V>, s: &Style, text_changed: bool) -> Moved {
    if text_changed || !same_layout(&n.style, s) {
        Moved::Layout
    } else if n.style.translate != s.translate || n.style.scale != s.scale {
        Moved::Position
    } else {
        Moved::Paint
    }
}
