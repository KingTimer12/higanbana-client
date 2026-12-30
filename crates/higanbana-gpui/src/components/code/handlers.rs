//! Handlers do CodeEditor: a lista de autocompletar pega as teclas que usa antes do
//! editor; snippets, busca e atalhos do app vêm depois; o resto é o teclado padrão.
//! Provedores (autocompletar, dica, assinatura) rodam aqui, com a view em mãos, e o
//! resultado fica no estado para o render mostrar.
use crate::code::{CodeEditorState, CompletionItem, CompletionRequest, CompletionTrigger, Diagnostic, HoverCard, HoverInfo};
use crate::cx::EventCx;
use crate::element::{Element, ElementId, PointerEvent, DEFAULT_PAGE};
use crate::input::{Key, KeyEvent};
use crate::cx::services::AppClipboard;
use crate::text_input::InputOutcome;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// Espera antes de mostrar a dica do mouse.
const HOVER_DELAY: Duration = Duration::from_millis(350);

pub(crate) type CompletionFn<V> = Rc<dyn Fn(&mut V, &CompletionRequest) -> Option<crate::code::Completion>>;
pub(crate) type HoverFn<V> = Rc<dyn Fn(&V, &str, usize) -> Option<HoverInfo>>;
pub(crate) type SignatureFn<V> = Rc<dyn Fn(&V, &str, usize) -> Option<crate::code::Signature>>;
pub(crate) type ChangeFn<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;
pub(crate) type AcceptFn<V> = Rc<dyn Fn(&mut V, &CompletionItem, &mut EventCx)>;
pub(crate) type KeyFn<V> = Rc<dyn Fn(&mut V, &KeyEvent, &mut EventCx) -> bool>;
pub(crate) type FormatFn<V> = Rc<dyn Fn(&V, &str) -> Option<String>>;

/// O que mudou o texto; decide se a lista abre, atualiza ou fecha.
#[derive(Clone, Copy, PartialEq)]
enum Edit {
    Typed(char),
    /// Backspace ou colar: vale como digitar a palavra que ficou antes do cursor.
    Rewrote,
    Other,
}

/// VK de `=`/`+` e `-` (OEM) e do `+`/`-` do teclado numérico.
const VK_PLUS: [u32; 2] = [0xBB, 0x6B];
const VK_MINUS: [u32; 2] = [0xBD, 0x6D];

/// Ganchos do app.
pub(crate) struct Hooks<V> {
    pub completion: Option<CompletionFn<V>>,
    pub hover: Option<HoverFn<V>>,
    pub signature: Option<SignatureFn<V>>,
    pub change: Option<ChangeFn<V>>,
    pub accept: Option<AcceptFn<V>>,
    pub key: Option<KeyFn<V>>,
    pub format: Option<FormatFn<V>>,
}

impl<V> Default for Hooks<V> {
    fn default() -> Self {
        Self { completion: None, hover: None, signature: None, change: None, accept: None, key: None, format: None }
    }
}

/// Tudo que os handlers dividem (um `Rc` por editor).
pub(crate) struct Shared<V, L> {
    pub lens: L,
    pub hooks: Hooks<V>,
    pub id: ElementId,
    pub find_id: ElementId,
    /// Caracteres que abrem a lista além das letras (`.`).
    pub triggers: Vec<char>,
    pub diagnostics: Rc<[Diagnostic]>,
    pub page: usize,
    pub find_enabled: bool,
    pub goto_id: ElementId,
    pub goto_enabled: bool,
    /// Tamanho da fonte sem zoom (Ctrl+0 volta a ele).
    pub base_font: f32,
    /// Atalho tratado que também gera caractere em alguns sistemas (Ctrl+Espaço vira
    /// espaço; Alt+Shift+F vira `Ï` no macOS): engole o caractere seguinte. Toda
    /// tecla nova zera, então não sobra para a próxima digitação.
    pub eat_char: Cell<bool>,
}

impl<V: 'static, L> Shared<V, L>
where
    L: Fn(&mut V) -> &mut CodeEditorState + Clone + 'static,
{
    /// Pergunta ao provedor e abre/atualiza/fecha a lista.
    fn request(&self, v: &mut V, trigger: CompletionTrigger) {
        let Some(f) = &self.hooks.completion else { return };
        let st = (self.lens)(v);
        if st.is_read_only() {
            return;
        }
        let (cursor, word, snap) = (st.caret(), st.word_before_caret(), st.snapshot());
        let req = CompletionRequest { text: snap.text(), cursor, word, trigger };
        let c = f(v, &req);
        (self.lens)(v).set_completion(c);
    }

    /// Os dados da lista mudaram (`refresh_completion`): refaz a consulta onde o cursor está.
    pub fn refresh(&self, v: &mut V, cx: &mut EventCx) {
        if (self.lens)(v).completion_open() {
            self.request(v, CompletionTrigger::Refresh);
            cx.notify();
        }
    }

    fn signature(&self, v: &mut V) {
        let Some(f) = &self.hooks.signature else { return };
        let st = (self.lens)(v);
        let (cursor, snap) = (st.caret(), st.snapshot());
        let sig = f(v, snap.text(), cursor);
        (self.lens)(v).signature = sig;
    }

    /// Depois de o texto mudar: avisa o app e decide a lista.
    fn edited(&self, v: &mut V, edit: Edit, cx: &mut EventCx) {
        let st = (self.lens)(v);
        st.hover = None;
        st.hover_probe = None;
        st.check_snippet();
        let open = st.completion_open();
        let opens = |c: &char| st.highlighter().word_char(*c) || self.triggers.contains(c);
        // Apagar: atualiza a lista aberta enquanto o trecho dela existe.
        let refresh = open && st.completion_anchor().is_some_and(|a| a <= st.caret());
        let trigger = match edit {
            Edit::Typed(c) => Some(c).filter(opens).map(CompletionTrigger::Typed),
            _ if refresh => Some(CompletionTrigger::Refresh),
            Edit::Rewrote => st.text()[..st.caret()].chars().next_back().filter(opens).map(CompletionTrigger::Typed),
            Edit::Other => None,
        };
        if trigger.is_none() {
            st.close_completion();
        }
        if let Some(t) = trigger {
            let t = if open { CompletionTrigger::Refresh } else { t };
            self.request(v, t);
        }
        self.signature(v);
        if let Some(f) = &self.hooks.change {
            f(v, cx);
        }
    }

    /// Depois de mover o cursor: lista fecha, snippet confere, assinatura atualiza.
    fn moved(&self, v: &mut V) {
        let st = (self.lens)(v);
        st.close_completion();
        st.check_snippet();
        st.hover = None;
        st.hover_probe = None;
        self.signature(v);
    }

    fn accept(&self, v: &mut V, cx: &mut EventCx) {
        let Some(item) = (self.lens)(v).accept_completion() else { return };
        self.signature(v);
        if let Some(f) = &self.hooks.accept {
            f(v, &item, cx);
        }
        if let Some(f) = &self.hooks.change {
            f(v, cx);
        }
    }

    /// Clique num item da lista.
    pub fn click_item(&self, v: &mut V, k: usize, cx: &mut EventCx) {
        (self.lens)(v).completion_select(k);
        self.accept(v, cx);
        cx.focus(self.id);
        cx.notify();
    }

    /// Teclas da lista aberta. `true` = tratada.
    fn popup_key(&self, v: &mut V, ev: &KeyEvent, cx: &mut EventCx) -> bool {
        let st = (self.lens)(v);
        if !st.completion_open() || ev.mods.ctrl || ev.mods.alt {
            return false;
        }
        match ev.key {
            Key::Down => st.completion_move(1),
            Key::Up => st.completion_move(-1),
            Key::PageDown => st.completion_move(8),
            Key::PageUp => st.completion_move(-8),
            Key::Escape => st.close_completion(),
            // No snippet, Tab é a próxima parada (`key`); Enter aceita.
            Key::Tab if st.in_snippet() => return false,
            Key::Enter | Key::Tab if !ev.mods.shift && st.completion_selected().is_some() => self.accept(v, cx),
            _ => return false,
        }
        true
    }

    /// Shift+Alt+F com formatador: troca o texto pelo formatado.
    fn format(&self, v: &mut V, cx: &mut EventCx) -> bool {
        let Some(f) = &self.hooks.format else { return false };
        let snap = (self.lens)(v).snapshot();
        let new = f(v, snap.text());
        if (self.lens)(v).format_with(|_| new) {
            self.edited(v, Edit::Other, cx);
        }
        true
    }

    fn key(&self, v: &mut V, ev: &KeyEvent, cx: &mut EventCx) -> bool {
        self.eat_char.set(false);
        if let Some(f) = &self.hooks.key
            && f(v, ev, cx)
        {
            return true;
        }
        if self.popup_key(v, ev, cx) {
            return true;
        }
        let (ctrl, shift, alt) = (ev.mods.ctrl, ev.mods.shift, ev.mods.alt);
        let st = (self.lens)(v);
        match ev.key {
            Key::Tab if !ctrl && !alt && !shift && st.in_snippet() => {
                st.next_snippet_stop();
                st.close_completion();
                self.signature(v);
                return true;
            }
            Key::Escape if !ctrl && !alt => {
                if st.in_snippet() {
                    st.snippet = None;
                } else if st.signature.is_some() {
                    st.signature = None;
                } else if st.find.is_open() {
                    st.close_find();
                } else if st.goto_open() {
                    st.close_goto();
                } else {
                    return false;
                }
                return true;
            }
            // Ctrl+Espaço; Alt+Esc no macOS (Cmd+Espaço é do Spotlight).
            Key::Space if ctrl && !alt => {
                self.eat_char.set(true);
                self.request(v, CompletionTrigger::Invoked);
                return true;
            }
            Key::Escape if alt => {
                self.request(v, CompletionTrigger::Invoked);
                return true;
            }
            Key::Char('f') if alt && shift && !ctrl && self.hooks.format.is_some() => {
                self.eat_char.set(true);
                return self.format(v, cx);
            }
            Key::Char('d') if ctrl && !alt && !shift => {
                st.select_next_occurrence();
                self.moved(v);
                return true;
            }
            Key::Char('g') if ctrl && !alt && !shift && self.goto_enabled => {
                st.open_goto();
                cx.focus(self.goto_id);
                return true;
            }
            Key::Other(k) if ctrl && !alt && VK_PLUS.contains(&k) => {
                st.zoom_by(self.base_font, 1.0);
                return true;
            }
            Key::Other(k) if ctrl && !alt && VK_MINUS.contains(&k) => {
                st.zoom_by(self.base_font, -1.0);
                return true;
            }
            Key::Char('0') if ctrl && !alt && !shift => {
                st.set_font_size(None);
                return true;
            }
            _ => {}
        }
        if self.find_enabled {
            let find = ev.command('f') && !shift;
            let replace = (ev.command('h') && !shift) || (ctrl && alt && ev.key == Key::Char('f'));
            if find || replace {
                st.open_find(replace);
                cx.focus(self.find_id);
                return true;
            }
            let next = ev.key == Key::F(3);
            if next && st.find.is_open() {
                st.find_step(if shift { -1 } else { 1 });
                self.moved(v);
                return true;
            }
        }
        let out = (self.lens)(v).handle_key(ev, &mut AppClipboard, self.page);
        match out {
            InputOutcome::Edited => self.edited(v, if ev.key == Key::Backspace || ev.command('v') { Edit::Rewrote } else { Edit::Other }, cx),
            InputOutcome::Moved => self.moved(v),
            InputOutcome::Ignored => return false,
        }
        true
    }

    fn char(&self, v: &mut V, c: char, cx: &mut EventCx) -> bool {
        if self.eat_char.replace(false) {
            return true;
        }
        match (self.lens)(v).handle_char(c) {
            InputOutcome::Edited => self.edited(v, Edit::Typed(c), cx),
            InputOutcome::Moved => self.moved(v),
            InputOutcome::Ignored => return false,
        }
        true
    }

    /// Mouse parado sobre o texto: agenda o cartão (problemas do ponto e a dica do provedor).
    fn hover(self: &Rc<Self>, v: &mut V, ev: &PointerEvent, cx: &mut EventCx) {
        if ev.pressed || (self.hooks.hover.is_none() && self.diagnostics.is_empty()) {
            return;
        }
        let Some(i) = ev.text_index else { return };
        let st = (self.lens)(v);
        if st.hover.as_ref().is_some_and(|h| h.range.contains(&i)) || st.hover_probe == Some(i) {
            return;
        }
        let had = st.hover.take().is_some();
        st.hover_probe = Some(i);
        if had {
            cx.notify();
        }
        let me = self.clone();
        cx.spawn_timer(HOVER_DELAY, move |v: &mut V, cx| {
            let st = (me.lens)(v);
            if st.hover_probe != Some(i) {
                return;
            }
            st.hover_probe = None;
            let text = st.snapshot();
            // No fim da linha (mouse depois do texto) não há palavra.
            if text.text().get(i..).is_none_or(|s| s.is_empty() || s.starts_with('\n')) {
                return;
            }
            let info = me.hooks.hover.as_ref().and_then(|f| f(v, text.text(), i));
            if let Some(card) = HoverCard::at(i, &me.diagnostics, info) {
                (me.lens)(v).hover = Some(card);
                cx.notify();
            }
        });
    }
}

/// Troca os handlers do `code_view` pelos do componente.
pub(crate) fn attach<V: 'static, L>(e: Element<V>, sh: Rc<Shared<V, L>>) -> Element<V>
where
    L: Fn(&mut V) -> &mut CodeEditorState + Clone + 'static,
{
    let edge = e.code_gutter_edge().unwrap_or_default();
    let (s1, s2, s3, s4, s5, s6) = (sh.clone(), sh.clone(), sh.clone(), sh.clone(), sh.clone(), sh);
    e.on_key_down(move |v, ev, cx| {
        if s1.key(v, ev, cx) {
            cx.stop_propagation();
            cx.notify();
        }
    })
    .on_char(move |v, c, cx| {
        if s2.char(v, c, cx) {
            cx.stop_propagation();
            cx.notify();
        }
    })
    .on_mouse_down(move |v, ev, cx| {
        let Some(i) = ev.text_index else { return };
        let st = (s3.lens)(v);
        st.click_at(i, ev.position.x < edge.get(), ev.mods.shift);
        st.hover_probe = None;
        s3.moved(v);
        cx.notify();
    })
    .on_mouse_move(move |v, ev, cx| {
        let Some(i) = ev.text_index.filter(|_| ev.pressed) else { return };
        if (s4.lens)(v).drag_to(i) {
            cx.notify();
        }
    })
    .on_mouse_move_passive(move |v, ev, cx| s5.hover(v, ev, cx))
    .on_hover(move |v, inside, cx| {
        if !inside {
            let st = (s6.lens)(v);
            st.hover_probe = None;
            if st.hover.take().is_some() {
                cx.notify();
            }
        }
    })
}

/// Linhas por página para a altura `h` (último layout) e a altura de linha estimada.
pub(crate) fn page_lines(h: Option<f32>, line_h: f32) -> usize {
    h.map_or(DEFAULT_PAGE, |h| ((h / line_h.max(1.0)).floor() as usize).saturating_sub(1).max(1))
}
