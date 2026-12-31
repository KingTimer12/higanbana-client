//! Roteamento de mouse: hover, clique, desce/sobe/move com captura e rolagem.
use crate::cx::EventCx;
use crate::element::{MouseEvent, PointerEvent, WheelEvent};
use crate::geometry::{point, Point};
use crate::gfx::{Modifiers, MouseButton};
use crate::style::Overflow;
use crate::tree::node::NodeKind;
use crate::tree::Tree;

/// Pixels lógicos por entalhe da roda.
pub const SCROLL_STEP: f32 = 48.0;

/// Janela e folga do duplo clique.
const DOUBLE_TIME: std::time::Duration = std::time::Duration::from_millis(500);
const DOUBLE_SLOP: f32 = 4.0;

impl<V> Tree<V> {
    /// Atualiza o hover. Devolve `true` se algum estilo de hover mudou (repintar).
    pub fn mouse_move(&mut self, p: Point) -> bool {
        self.mouse = Some(p);
        let before = self.hover_owner(self.hovered);
        self.hovered = self.hit_test(p).map(|i| i as u32);
        before != self.hover_owner(self.hovered)
    }

    /// Mouse saiu da janela.
    pub fn mouse_leave(&mut self) -> bool {
        self.mouse = None;
        let before = self.hover_owner(self.hovered);
        self.hovered = None;
        before.is_some()
    }

    /// Movimento completo: hover, `on_mouse_move` (do capturado, durante arraste)
    /// e `on_hover`. Devolve `true` se precisa repintar.
    pub fn pointer_move(&mut self, p: Point, mods: Modifiers, view: &mut V, cx: &mut EventCx) -> bool {
        if self.scrollbar_drag.is_some() {
            self.mouse = Some(p);
            return self.scrollbar_move(p);
        }
        let repaint = self.mouse_move(p);
        if self.drag.is_some() && self.drag_move(p, view, cx) {
            self.update_hover_owners(view, cx);
            return true;
        }
        let target = match self.captured.and_then(|k| self.resolve(k)) {
            Some(c) => Some(c),
            None => self.hit_test(p).and_then(|i| self.nearest(i, |n| !n.disabled && n.interact.as_ref().is_some_and(|x| x.on_mouse_move.is_some()))),
        };
        if let Some(t) = target {
            let ev = self.pointer_event(t, p, MouseButton::Left, mods);
            if let Some(h) = self.nodes[t].interact.as_ref().and_then(|x| x.on_mouse_move.as_ref()) {
                h(view, &ev, cx);
            }
        }
        // Ouvintes passivos: o nó sob o mouse e todos os pais.
        let mut at = self.hit_test(p);
        while let Some(i) = at {
            if let Some(h) = self.nodes[i].interact.as_ref().and_then(|x| x.on_move_passive.as_ref()) {
                let ev = self.pointer_event(i, p, MouseButton::Left, mods);
                h(view, &ev, cx);
            }
            let up = self.nodes[i].parent;
            at = (up != crate::tree::node::NO_PARENT).then_some(up as usize);
        }
        self.update_hover_owners(view, cx);
        repaint
    }

    /// Botão pressionado. Devolve `true` se mexeu numa barra de rolagem (repintar).
    pub fn mouse_down(&mut self, p: Point, button: MouseButton, mods: Modifiers, view: &mut V, cx: &mut EventCx) -> bool {
        self.mouse = Some(p);
        if self.dismiss_outside(p, view, cx) {
            self.pressed = None;
            return false;
        }
        let hit = self.hit_test(p);
        if button == MouseButton::Left && hit.is_some_and(|h| self.scrollbar_press(h, p)) {
            self.pressed = None;
            return true;
        }
        if button == MouseButton::Left {
            self.button_down = true;
            self.focus_from_click(hit);
            self.drag_arm(hit, p);
        }
        self.pressed = if button == MouseButton::Left { self.clickable_at(p).map(|i| self.press_key(i)) } else { None };
        let pointer = |n: &crate::tree::node::Node<V>| !n.disabled && n.interact.as_ref().is_some_and(|x| x.has_pointer());
        let Some(t) = hit.and_then(|i| self.nearest(i, pointer)) else { return false };
        let ev = self.pointer_event(t, p, button, mods);
        let x = self.nodes[t].interact.as_ref().expect("filtrado acima");
        if button == MouseButton::Left && x.on_mouse_move.is_some() {
            self.captured = Some(self.key_of(t));
        }
        if let Some(h) = &x.on_mouse_down {
            h(view, &ev, cx);
        }
        false
    }

    /// Solta o botão: `on_mouse_up` (do capturado, se houver) e o clique se o elemento
    /// é o mesmo do `mouse_down`. Devolve `true` se o handler de clique rodou.
    pub fn mouse_up(&mut self, p: Point, button: MouseButton, mods: Modifiers, view: &mut V, cx: &mut EventCx) -> bool {
        self.mouse_up_at(p, button, mods, view, cx, std::time::Instant::now())
    }

    /// `mouse_up` com a hora do evento (o duplo clique compara horas).
    pub(crate) fn mouse_up_at(&mut self, p: Point, button: MouseButton, mods: Modifiers, view: &mut V, cx: &mut EventCx, now: std::time::Instant) -> bool {
        self.mouse = Some(p);
        if button == MouseButton::Left && self.scrollbar_drag.take().is_some() {
            self.button_down = false;
            return false;
        }
        if button == MouseButton::Left && self.drag.is_some() && self.drag_release(p, view, cx) {
            self.button_down = false;
            self.captured = None;
            return false;
        }
        if button == MouseButton::Left {
            self.drag = None;
        }
        let captured = if button == MouseButton::Left { self.captured.take().and_then(|k| self.resolve(k)) } else { None };
        if button == MouseButton::Left {
            self.button_down = false;
        }
        let up = |n: &crate::tree::node::Node<V>| !n.disabled && n.interact.as_ref().is_some_and(|x| x.on_mouse_up.is_some());
        if let Some(t) = captured.or_else(|| self.hit_test(p).and_then(|i| self.nearest(i, up))) {
            let ev = self.pointer_event(t, p, button, mods);
            if let Some(h) = self.nodes[t].interact.as_ref().and_then(|x| x.on_mouse_up.as_ref()) {
                h(view, &ev, cx);
            }
        }
        let pressed = self.pressed.take();
        if let Some(d) = match button {
            MouseButton::Back => Some(crate::gfx::NavDirection::Back),
            MouseButton::Forward => Some(crate::gfx::NavDirection::Forward),
            _ => None,
        } {
            let nav = |n: &crate::tree::node::Node<V>| !n.disabled && n.interact.as_ref().is_some_and(|x| x.on_navigate.is_some());
            if let Some(t) = self.hit_test(p).and_then(|i| self.nearest(i, nav))
                && let Some(h) = self.nodes[t].interact.as_ref().and_then(|x| x.on_navigate.as_ref()) {
                    h(view, d, cx);
                }
        }
        if button != MouseButton::Left {
            return false;
        }
        match (pressed, self.clickable_at(p)) {
            (Some(key), Some(b)) if key == self.press_key(b) => {
                let ev = MouseEvent { position: p, button, mods };
                if let Some(h) = &self.nodes[b].on_click {
                    h(view, &ev, cx);
                }
                let double = self.last_click.as_ref().is_some_and(|(k, at, t)| {
                    *k == key && now.duration_since(*t) <= DOUBLE_TIME && (at.x - p.x).abs() <= DOUBLE_SLOP && (at.y - p.y).abs() <= DOUBLE_SLOP
                });
                if double {
                    self.last_click = None;
                    if let Some(h) = self.nodes[b].interact.as_ref().and_then(|x| x.on_double_click.as_ref()) {
                        h(view, &ev, cx);
                    }
                } else {
                    self.last_click = Some((key, p, now));
                }
                true
            }
            _ => false,
        }
    }

    /// Roda do mouse completa: primeiro o `on_wheel` mais próximo sob o mouse; se ele
    /// não chamar `stop_propagation`, rola como `scroll_by`. Devolve `true` se algo mudou
    /// (handler consumiu a roda ou um contêiner rolou).
    pub fn wheel(&mut self, dx: f32, dy: f32, mods: Modifiers, view: &mut V, cx: &mut EventCx) -> bool {
        let hit = self.mouse.and_then(|p| self.hit_test(p));
        let target = hit.and_then(|i| self.nearest(i, |n| !n.disabled && n.interact.as_ref().is_some_and(|x| x.on_wheel.is_some())));
        if let (Some(t), Some(position)) = (target, self.mouse)
            && let Some(h) = self.nodes[t].interact.as_ref().and_then(|x| x.on_wheel.as_ref())
        {
            let bounds = self.nodes[t].rect;
            let local = point(position.x - bounds.origin.x, position.y - bounds.origin.y);
            h(view, &WheelEvent { delta: point(dx, dy), position, local, bounds, mods }, cx);
            if cx.propagation_stopped() {
                return true;
            }
        }
        self.scroll_by(dx, dy, mods.shift)
    }

    /// Rola o contêiner de rolagem mais próximo sob o mouse.
    /// `delta_y` em entalhes (positivo = roda para cima). Devolve `true` se mudou.
    pub fn scroll(&mut self, delta_y: f32) -> bool {
        self.scroll_by(0.0, delta_y, false)
    }

    /// Roda em x e y (entalhes). Com `shift`, a roda vertical rola contêineres horizontais.
    /// Vai para o contêiner mais próximo que rola no eixo com movimento.
    pub fn scroll_by(&mut self, dx: f32, dy: f32, shift: bool) -> bool {
        let Some(p) = self.mouse else { return false };
        let Some(hit) = self.hit_test(p) else { return false };
        let (hx, vy) = if shift { (dx + dy, 0.0) } else { (dx, dy) };
        let target = self.nearest(hit, |n| {
            if let NodeKind::Code(c) = &n.kind {
                return n.id.is_some() && ((vy != 0.0 && c.max.1 > 0.0) || (hx != 0.0 && c.max.0 > 0.0));
            }
            if let NodeKind::Flow(f) = &n.kind {
                return n.id.is_some() && vy != 0.0 && f.max > 0.0;
            }
            let rolls = match n.style.overflow {
                Overflow::Scroll => vy != 0.0 && n.scroll_max > 0.0,
                Overflow::ScrollX => hx != 0.0 && n.scroll_max > 0.0,
                Overflow::ScrollXY => (vy != 0.0 && n.scroll_max > 0.0) || (hx != 0.0 && n.scroll_max_x > 0.0),
                _ => false,
            };
            rolls && n.id.is_some()
        });
        let Some(t) = target else { return false };
        if matches!(self.nodes[t].kind, NodeKind::Code(_)) {
            return self.scroll_code_by(t, hx, vy);
        }
        if matches!(self.nodes[t].kind, NodeKind::Flow(_)) {
            return self.scroll_flow_by(t, vy);
        }
        let changed = match self.nodes[t].style.overflow {
            Overflow::ScrollX => self.set_axis_offset(t, true, self.axis_offset(t, true) - hx * SCROLL_STEP),
            Overflow::ScrollXY => {
                let x = hx != 0.0 && self.set_axis_offset(t, true, self.axis_offset(t, true) - hx * SCROLL_STEP);
                let y = vy != 0.0 && self.set_axis_offset(t, false, self.axis_offset(t, false) - vy * SCROLL_STEP);
                x | y
            }
            _ => self.set_axis_offset(t, false, self.axis_offset(t, false) - vy * SCROLL_STEP),
        };
        if changed {
            self.reposition();
        }
        changed
    }

    /// O ponteiro está capturado por algum elemento (arraste em curso)?
    pub fn is_captured(&self) -> bool {
        self.captured.is_some()
    }

    pub(crate) fn clickable_at(&self, p: Point) -> Option<usize> {
        self.hit_test(p).and_then(|i| self.nearest(i, |n| n.on_click.is_some() || n.interact.as_ref().is_some_and(|x| x.on_double_click.is_some()))).filter(|&i| !self.nodes[i].disabled)
    }

    fn pointer_event(&self, i: usize, p: Point, button: MouseButton, mods: Modifiers) -> PointerEvent {
        let n = &self.nodes[i];
        let local = point(p.x - n.rect.origin.x, p.y - n.rect.origin.y);
        let text_index = match &n.kind {
            NodeKind::TextField(f) => Some(field_index(&f.data.text, &f.carets, (p.x - n.content.origin.x) / n.paint_scale.max(1e-6) + f.scroll)),
            NodeKind::Code(c) => Some(crate::tree::code::code_index(n, c, p)),
            NodeKind::Flow(f) => crate::tree::flow::flow_index(n, f, p),
            _ => None,
        };
        PointerEvent { position: p, local, bounds: n.rect, button, mods, pressed: self.button_down, text_index }
    }
}

/// Índice de byte da fronteira de caractere mais próxima de `x`.
fn field_index(text: &str, carets: &[f32], x: f32) -> usize {
    let k = carets
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
        .map_or(0, |(k, _)| k);
    text.char_indices().nth(k).map_or(text.len(), |(b, _)| b)
}
