//! Texto somente leitura que se seleciona e copia, sobre o mesmo layout da `TextArea`. O estado
//! (a seleção) não passa pela view: os handlers e a árvore dividem um `Rc`, e a cada
//! reconstrução a árvore repassa a seleção do elemento anterior de mesmo id (`adopt`).
use super::flow::FlowData;
use super::{element, Element, ElementId, FlowColors, Kind};
use crate::cx::EventCx;
use crate::gfx::{CursorStyle, MouseButton};
use crate::input::{Key, KeyEvent};
use crate::rich::layout::FlowSettings;
use crate::rich::RichTextState;
use crate::style::Styled;
use crate::text_input::SystemClipboard;
use std::cell::RefCell;
use std::rc::Rc;

/// Estado dividido entre os handlers e o nó da árvore.
pub(crate) type Shared = Rc<RefCell<RichTextState>>;

pub(crate) fn selectable_text<V: 'static>(id: impl Into<ElementId>, text: &str, colors: FlowColors) -> Element<V> {
    let state: Shared = Rc::new(RefCell::new(RichTextState::with_text(text).read_only(true)));
    let data = {
        let s = state.borrow();
        FlowData {
            doc: s.doc.clone(),
            caret: 0,
            anchor: 0,
            epoch: s.epoch(),
            placeholder: "".into(),
            colors,
            // Entrelinha do próprio texto: no mesmo tamanho, ocupa o que `text(..)` ocuparia.
            settings: FlowSettings { rich: false, line_height: 1.0, ..FlowSettings::default() },
            padding: (0.0, 0.0),
            min_lines: None,
            max_lines: None,
            view: s.view.clone(),
            selectable: Some(state.clone()),
        }
    };
    let (s1, s2, s3, s4) = (state.clone(), state.clone(), state.clone(), state);
    let mut e = element(Kind::Flow(Box::new(data)), Default::default());
    e.style.text.wrap = Some(true);
    e.track_focus(id)
        .cursor(CursorStyle::Text)
        // Copiar o que está selecionado vence um "cmd-c" da janela.
        .claim_keys(|ev| ev.command('c') || ev.command('a'))
        .on_key_down(move |_, ev, cx| {
            if selection_key(&mut s1.borrow_mut(), ev, cx) {
                cx.stop_propagation();
                cx.notify();
            }
        })
        .on_mouse_down(move |_, ev, cx| {
            // Outro botão (menu de contexto) mantém a seleção.
            let Some(i) = ev.text_index.filter(|_| ev.button == MouseButton::Left) else { return };
            s2.borrow_mut().set_caret(i, ev.mods.shift);
            cx.notify();
        })
        .on_mouse_move(move |_, ev, cx| {
            let Some(i) = ev.text_index.filter(|_| ev.pressed) else { return };
            let mut s = s3.borrow_mut();
            if s.caret() != i {
                s.set_caret(i, true);
                cx.notify();
            }
        })
        .on_double_click(move |_, _, cx| {
            let mut s = s4.borrow_mut();
            let at = s.caret();
            s.select_word_at(at);
            cx.notify();
        })
}

/// Só as teclas que fazem sentido sem cursor visível; o resto (setas que rolam a tela, Tab,
/// Escape) segue para os ancestrais.
fn selection_key(s: &mut RichTextState, ev: &KeyEvent, cx: &mut EventCx) -> bool {
    if ev.command('c') && s.has_selection() {
        cx.clipboard_set_text(s.selected_text());
        return true;
    }
    if ev.command('a') {
        s.select_all();
        return true;
    }
    let nav = matches!(ev.key, Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End);
    nav && ev.mods.shift && s.has_selection() && s.handle_key(ev, &mut SystemClipboard, false).handled()
}

impl FlowData {
    /// Herda a seleção de `old` (o mesmo id no frame anterior). Se o texto mudou, ela só fica
    /// quando o trecho continua igual no mesmo lugar (ex.: resposta que cresce no fim).
    pub(crate) fn adopt(&mut self, old: &Shared) {
        let Some(new) = self.selectable.clone() else { return };
        let mut n = new.borrow_mut();
        // O mesmo estado: o nó veio pronto (`cx.memo`) e só falta copiar a seleção de agora.
        if !Rc::ptr_eq(&new, old) {
            let mut o = old.borrow_mut();
            if n.text() == o.text() {
                // Troca inteira: o documento continua o mesmo `Rc` e o layout não é refeito.
                std::mem::swap(&mut *n, &mut *o);
            } else if o.has_selection() && n.text().get(o.selection()) == Some(o.selected_text()) {
                n.set_caret(o.anchor(), false);
                n.set_caret(o.caret(), true);
            }
        }
        (self.doc, self.view) = (n.doc.clone(), n.view.clone());
        (self.caret, self.anchor, self.epoch) = (n.caret(), n.anchor(), n.epoch());
    }
}
