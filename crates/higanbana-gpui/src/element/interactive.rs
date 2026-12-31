//! Construtores de interação: foco, teclado, ponteiro, hover e desabilitado.
use super::handlers::{Interactivity, PointerEvent};
use super::{Element, ElementId};
use crate::cx::EventCx;
use crate::input::KeyEvent;
use crate::style::Style;

impl<V> Element<V> {
    pub(crate) fn interact(&mut self) -> &mut Interactivity<V> {
        self.interact.get_or_insert_with(Default::default)
    }

    /// Pode receber foco (clique ou Tab). Precisa de `.id(...)` para o foco
    /// sobreviver às reconstruções; prefira `.track_focus(id)`.
    pub fn focusable(mut self) -> Self {
        self.interact().focusable = true;
        self
    }

    /// `.id(id).focusable()`: o foco é seguido por este id.
    pub fn track_focus(self, id: impl Into<ElementId>) -> Self {
        self.id(id).focusable()
    }

    /// Clique aqui dentro não mexe no foco: quem o tinha (o editor dono de uma lista flutuante,
    /// uma barra de formatação) continua com ele. Um filho focável ainda recebe o foco.
    pub fn keep_focus(mut self) -> Self {
        self.interact().keep_focus = true;
        self
    }

    /// Estilo aplicado enquanto o elemento tem foco (sem relayout).
    pub fn focus(mut self, f: impl Fn(Style) -> Style + 'static) -> Self {
        self.interact().focus_style = Some(Box::new(f));
        self
    }

    /// Desabilitado: sem clique, foco, hover nem handlers (no elemento e nos filhos).
    pub fn disabled(mut self, disabled: bool) -> Self {
        if disabled || self.interact.is_some() {
            self.interact().disabled = disabled;
        }
        self
    }

    /// Estilo aplicado quando `.disabled(true)` (ex.: opacidade 0.5).
    pub fn disabled_style(mut self, f: impl Fn(Style) -> Style + 'static) -> Self {
        self.interact().disabled_style = Some(Box::new(f));
        self
    }

    /// Teclas que, com o foco aqui (ou num descendente), passam pelos `on_key_down` antes dos
    /// atalhos da janela (`App::bind`), que normalmente vencem: `.claim_keys(|ev| ev.key == Key::Enter
    /// && ev.mods.command())`. Se nenhum handler parar a propagação, o atalho roda como sempre.
    pub fn claim_keys(mut self, f: impl Fn(&KeyEvent) -> bool + 'static) -> Self {
        self.interact().claim_keys = Some(Box::new(f));
        self
    }

    /// Tecla pressionada com o foco neste elemento ou num descendente.
    /// Chame `cx.stop_propagation()` para não chegar aos ancestrais.
    pub fn on_key_down(mut self, f: impl Fn(&mut V, &KeyEvent, &mut EventCx) + 'static) -> Self {
        self.interact().on_key_down = Some(Box::new(f));
        self
    }

    /// Caractere digitado (já com shift/IME aplicados), mesma propagação das teclas.
    pub fn on_char(mut self, f: impl Fn(&mut V, char, &mut EventCx) + 'static) -> Self {
        self.interact().on_char = Some(Box::new(f));
        self
    }

    /// Botão desceu sobre o elemento. Com `on_mouse_move`, o ponteiro fica capturado
    /// até soltar (arraste continua fora da caixa).
    pub fn on_mouse_down(mut self, f: impl Fn(&mut V, &PointerEvent, &mut EventCx) + 'static) -> Self {
        self.interact().on_mouse_down = Some(Box::new(f));
        self
    }

    /// Botão subiu sobre o elemento (ou em qualquer lugar, se ele capturou o ponteiro).
    pub fn on_mouse_up(mut self, f: impl Fn(&mut V, &PointerEvent, &mut EventCx) + 'static) -> Self {
        self.interact().on_mouse_up = Some(Box::new(f));
        self
    }

    /// Botões laterais do mouse soltos sobre o elemento (voltar/avançar).
    /// Sobe até o primeiro ancestral com handler.
    pub fn on_navigate(mut self, f: impl Fn(&mut V, crate::gfx::NavDirection, &mut EventCx) + 'static) -> Self {
        self.interact().on_navigate = Some(Box::new(f));
        self
    }

    /// Mouse moveu sobre o elemento, ou em qualquer lugar durante a captura.
    pub fn on_mouse_move(mut self, f: impl Fn(&mut V, &PointerEvent, &mut EventCx) + 'static) -> Self {
        self.interact().on_mouse_move = Some(Box::new(f));
        self
    }

    /// Qualquer movimento do mouse dentro do elemento, mesmo sobre filhos com
    /// `on_mouse_move` próprio (ex.: mostrar controles de player).
    pub fn on_mouse_move_passive(mut self, f: impl Fn(&mut V, &PointerEvent, &mut EventCx) + 'static) -> Self {
        self.interact().on_move_passive = Some(Box::new(f));
        self
    }

    /// Mouse entrou (`true`) ou saiu (`false`) do elemento. Use com `.id(...)`.
    pub fn on_hover(mut self, f: impl Fn(&mut V, bool, &mut EventCx) + 'static) -> Self {
        self.interact().on_hover = Some(Box::new(f));
        self
    }

    /// Roda do mouse sobre o elemento (ou um filho), antes de rolar o contêiner: delta em
    /// entalhes (y positivo = para cima) e modificadores. Chame `cx.stop_propagation()` para
    /// consumir a roda (nada rola). Com a posição do mouse: [`on_wheel_event`](Self::on_wheel_event).
    pub fn on_wheel(self, f: impl Fn(&mut V, crate::geometry::Point, crate::gfx::Modifiers, &mut EventCx) + 'static) -> Self {
        self.on_wheel_event(move |v, ev, cx| f(v, ev.delta, ev.mods, cx))
    }

    /// Como `on_wheel`, com o evento inteiro: onde está o mouse e a caixa do elemento (zoom em
    /// volta do ponteiro). Os dois ocupam o mesmo lugar: vale o último chamado.
    pub fn on_wheel_event(mut self, f: impl Fn(&mut V, &super::handlers::WheelEvent, &mut EventCx) + 'static) -> Self {
        self.interact().on_wheel = Some(Box::new(f));
        self
    }

    /// Segundo clique no mesmo elemento em até 500 ms e 4 px. O `on_click` dispara nos dois.
    pub fn on_double_click(mut self, f: impl Fn(&mut V, &super::handlers::MouseEvent, &mut EventCx) + 'static) -> Self {
        self.interact().on_double_click = Some(Box::new(f));
        self
    }

    /// Fonte de arraste: com o botão esquerdo segurado e o mouse a mais de
    /// `DRAG_THRESHOLD` px, vira arraste com o payload gerado por `payload` (abaixo
    /// disso o clique vale). Dê `.id(...)` para a fonte aparecer em `DragInfo::source`.
    pub fn draggable<T: 'static>(mut self, payload: impl Fn(&V) -> T + 'static) -> Self {
        self.interact().drag_source = Some(Box::new(move |v| std::rc::Rc::new(payload(v)) as crate::input::DragPayload));
        self
    }

    /// Fim do arraste que começou aqui; `true` = cancelado (Esc ou soltou fora de um alvo).
    pub fn on_drag_end(mut self, f: impl Fn(&mut V, bool, &mut EventCx) + 'static) -> Self {
        self.interact().on_drag_end = Some(Box::new(f));
        self
    }

    /// Alvo de soltura: `accept` filtra o payload; `on_drop` recebe a soltura. Com alvos
    /// aninhados ganha o mais interno que aceita.
    pub fn drop_target(
        mut self,
        accept: impl Fn(&dyn std::any::Any) -> bool + 'static,
        on_drop: impl Fn(&mut V, &crate::input::DropEvent, &mut EventCx) + 'static,
    ) -> Self {
        self.interact().drop_target = Some((Box::new(accept), Box::new(on_drop)));
        self
    }

    /// Alvo de arquivos arrastados do SO (Explorer/Finder): recebe a soltura quando é o
    /// alvo mais interno sob o ponto. Destaque durante o arrasto com `cx.file_drag()`
    /// (`over` traz o `.id` deste elemento).
    pub fn on_file_drop(mut self, f: impl Fn(&mut V, &crate::input::FileDropEvent, &mut EventCx) + 'static) -> Self {
        self.interact().on_file_drop = Some(Box::new(f));
        self
    }

    /// `drop_target` que aceita payloads do tipo `T`.
    pub fn on_drop<T: 'static>(self, f: impl Fn(&mut V, &T, &crate::input::DropEvent, &mut EventCx) + 'static) -> Self {
        self.drop_target(
            |p| p.is::<T>(),
            move |v, ev, cx| {
                if let Some(t) = ev.payload::<T>() {
                    f(v, t, ev, cx);
                }
            },
        )
    }
}
