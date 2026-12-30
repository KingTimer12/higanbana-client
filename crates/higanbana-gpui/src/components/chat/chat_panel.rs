//! `ChatPanel`: lista virtualizada de mensagens com alturas medidas, markdown somente
//! leitura, blocos de código com Copiar e "Inserir no editor", indicador digitando e
//! entrada onde Enter envia.
use crate::labels::labels;
use super::chat_state::{dot_alpha, keep_following, ChatPart, ChatRole, ChatState};
use crate::anim::{Easing, Transition};
use crate::components::basic::{Button, Component, EmptyState};
use crate::components::form::TextArea;
use crate::components::list::VirtualList;
use crate::components::overlay::common::{sub, sub_i};
use crate::components::shared::{ComponentSize, Variant};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, flow_view, text, Element, ElementId, Kind, CODE_FONT};
use crate::style::{pct, Styled};
use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// Altura estimada de uma mensagem ainda não medida.
pub const CHAT_ESTIMATE: f32 = 64.0;
const GAP: f32 = 12.0;
const DOTS: Transition = Transition::ms(1200).easing(Easing::Linear);

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut ChatState>;
type TextFn<V> = Rc<dyn Fn(&mut V, &str, &mut EventCx)>;
type StopFn<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;
type EntryFn<'a, V> = Box<dyn Fn(u64, &mut RenderCx<'_, V>) -> Element<V> + 'a>;

/// Painel de chat. O `ChatState` mora na view; `lens` diz onde.
///
/// ```ignore
/// ChatPanel::new("chat", &self.chat, |v: &mut App| &mut v.chat)
///     .on_send(|v, texto, cx| v.perguntar(texto, cx))
///     .on_insert(|v, codigo, cx| v.editor.insert(codigo))
///     .insert_when(|lang| lang == "sql")
///     .entry(|chave, cx| self.ferramenta(chave, cx)) // de `ChatState::push_entry(chave)`
///     .render(cx)
/// ```
pub struct ChatPanel<'a, V> {
    id: ElementId,
    state: &'a ChatState,
    lens: Lens<V>,
    send: Option<TextFn<V>>,
    insert: Option<TextFn<V>>,
    stop: Option<StopFn<V>>,
    insert_when: Option<Box<dyn Fn(&str) -> bool + 'a>>,
    entry: Option<EntryFn<'a, V>>,
    accessory: Option<Element<V>>,
    disabled: bool,
    placeholder: Option<Cow<'static, str>>,
    empty_title: Cow<'static, str>,
    empty_desc: Option<Cow<'static, str>>,
}

impl<'a, V: 'static> ChatPanel<'a, V> {
    pub fn new(id: impl Into<ElementId>, state: &'a ChatState, lens: impl Fn(&mut V) -> &mut ChatState + 'static) -> Self {
        Self {
            id: id.into(),
            state,
            lens: Rc::new(lens),
            send: None,
            insert: None,
            stop: None,
            insert_when: None,
            entry: None,
            accessory: None,
            disabled: false,
            placeholder: None,
            empty_title: labels().chat_empty.into(),
            empty_desc: None,
        }
    }

    /// Enter (ou o botão Enviar) com texto: recebe o texto aparado; a entrada é limpa.
    pub fn on_send(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.send = Some(Rc::new(f));
        self
    }

    /// Mostra "Inserir no editor" nos blocos de código; recebe o código.
    pub fn on_insert(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.insert = Some(Rc::new(f));
        self
    }

    /// Em quais blocos o botão de inserir aparece, pela linguagem escrita depois de ``` (vazia
    /// quando não há). Padrão: todos.
    pub fn insert_when(mut self, f: impl Fn(&str) -> bool + 'a) -> Self {
        self.insert_when = Some(Box::new(f));
        self
    }

    /// Desenha os itens de `ChatState::push_entry` (chamada de ferramenta, plano, aviso), pela
    /// chave. Ficam na mesma lista virtualizada, com a altura que o conteúdo tiver.
    pub fn entry(mut self, f: impl Fn(u64, &mut RenderCx<'_, V>) -> Element<V> + 'a) -> Self {
        self.entry = Some(Box::new(f));
        self
    }

    /// Linha do app abaixo da entrada (ex.: uma caixa "enviar o esquema junto").
    pub fn accessory(mut self, e: impl Into<Element<V>>) -> Self {
        self.accessory = Some(e.into());
        self
    }

    /// Não envia (agente desligado). A conversa continua legível.
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    /// Texto da entrada vazia neste render (ex.: outro com o agente desligado). Vence o que
    /// estiver em `ChatState::input`.
    pub fn placeholder(mut self, p: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = Some(p.into());
        self
    }

    /// Mostra "Parar" durante o streaming.
    pub fn on_stop(mut self, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        self.stop = Some(Rc::new(f));
        self
    }

    /// Título e descrição da conversa vazia.
    pub fn empty(mut self, title: impl Into<Cow<'static, str>>, description: impl Into<Cow<'static, str>>) -> Self {
        self.empty_title = title.into();
        self.empty_desc = Some(description.into());
        self
    }

    /// Id do contêiner de rolagem (para `scroll_to`).
    pub fn list_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "list")
    }

    /// Id do conteúdo da mensagem `i` (medido pelo layout).
    pub fn message_id(id: impl Into<ElementId>, i: usize) -> ElementId {
        sub_i(id.into(), "msg", i)
    }

    /// Id da entrada de texto.
    pub fn input_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "input")
    }

    fn code_block(&self, cx: &mut RenderCx<'_, V>, i: usize, j: usize, lang: &str, code: &str) -> Element<V> {
        let t = cx.theme();
        let code_owned: Rc<str> = code.into();
        let c = code_owned.clone();
        let copy = Button::new(sub_i(sub_i(self.id, "copy", i), "p", j), labels().copy)
            .size(ComponentSize::Compact)
            .variant(Variant::Ghost)
            .on_click(move |_: &mut V, _, cx| cx.clipboard_set_text(&c))
            .render(cx);
        let mut head = div()
            .flex_row()
            .items_center()
            .gap(4.0)
            .px(8.0)
            .py(2.0)
            .bg(t.muted)
            .child(text(if lang.is_empty() { labels().code.to_owned() } else { lang.to_owned() }).text_size(t.typography.xs).text_color(t.muted_foreground))
            .child(div().flex_1())
            .child(copy);
        if let Some(f) = self.insert.clone().filter(|_| self.insert_when.as_ref().is_none_or(|w| w(lang))) {
            let c = code_owned.clone();
            let ins = Button::new(sub_i(sub_i(self.id, "insert", i), "p", j), labels().insert)
                .size(ComponentSize::Compact)
                .variant(Variant::Ghost)
                .on_click(move |v: &mut V, _, cx| f(v, &c, cx))
                .render(cx);
            head = head.child(ins);
        }
        let mut body = div().flex_col().px(12.0).py(8.0).font_family(CODE_FONT).text_size(t.typography.sm).whitespace_nowrap().overflow_hidden();
        for line in code_owned.split('\n') {
            body = body.child(text(if line.is_empty() { " ".to_owned() } else { line.to_owned() }));
        }
        div().flex_col().flex_shrink_0().rounded(t.radius - 2.0).border(1.0, t.border).bg(t.muted.alpha(0.5)).overflow_hidden().child(head).child(body)
    }

    fn typing(&self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let p = cx.animate_loop(sub(self.id, "dots"), DOTS);
        let mut row = div().flex_row().gap(4.0).py(6.0);
        for k in 0..3 {
            row = row.child(div().w(6.0).h(6.0).rounded(3.0).bg(t.muted_foreground.alpha(dot_alpha(p, k))));
        }
        row
    }

    fn message(&self, cx: &mut RenderCx<'_, V>, i: usize) -> Element<V> {
        let t = cx.theme();
        let st = self.state;
        let m = &st.messages()[i];
        let row = div().flex_row().w(pct(100.0)).px(16.0).flex_shrink_0().id(Self::message_id(self.id, i)).track_bounds();
        if let ChatRole::Entry(key) = m.role {
            let el = self.entry.as_ref().map_or_else(div, |f| f(key, cx));
            st.built(i, Some(outline(&el)));
            return row.text_size(t.typography.sm).text_color(t.foreground).child(div().flex_col().flex_1().min_w(0.0).child(el));
        }
        st.built(i, None);
        let mut col = div().flex_col().gap(8.0).text_size(t.typography.sm).text_color(t.foreground);
        for (j, part) in m.parts().iter().enumerate() {
            col = col.child(match part {
                ChatPart::Code { lang, code } => self.code_block(cx, i, j, lang, code),
                ChatPart::Text(k) => {
                    let (lens, k) = (self.lens.clone(), *k);
                    let rich = m.rich(k).expect("trecho de texto");
                    flow_view(sub_i(sub_i(self.id, "txt", i), "p", j), rich, move |v: &mut V| lens(v).text_mut(i, k), true).w(pct(100.0)).flex_shrink_0()
                }
            });
        }
        if m.streaming && m.parts().is_empty() {
            col = col.child(self.typing(cx));
        }
        let user = m.role == ChatRole::User;
        let bubble = if user { col.max_w(pct(80.0)).px(12.0).py(8.0).rounded(t.radius_lg).bg(t.secondary).text_color(t.secondary_foreground) } else { col.w(pct(100.0)) };
        if user { row.justify_end() } else { row }.child(bubble)
    }
}

impl<V: 'static> Component<V> for ChatPanel<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let st = self.state;
        let id = self.id;
        let list = Self::list_id(id);

        // Alturas do quadro anterior: grava as que faltavam e as que mudaram.
        if let Some(sz) = cx.scroll_view_size(list) {
            st.set_width(sz.width);
        }
        let mut pending = false;
        for i in 0..st.len() {
            if !st.can_measure(i) {
                continue;
            }
            // Sem bounds = não construída (fora da faixa): fica com a estimativa.
            if let Some(r) = cx.bounds(Self::message_id(id, i)) {
                pending |= st.record_height(i, r.size.height);
            }
        }

        let (offset, max) = (cx.scroll_offset(list), cx.scroll_max(list));
        let following = keep_following(st.following.get(), st.last_offset.get(), offset, max);
        st.following.set(following);
        st.last_offset.set(offset);
        if following {
            cx.scroll_to(list, f32::MAX);
        }

        let body: Element<V> = if st.is_empty() {
            let mut e = EmptyState::new(self.empty_title.clone()).icon("inbox");
            if let Some(d) = self.empty_desc.clone() {
                e = e.description(d);
            }
            div().flex_1().min_h(0.0).items_center().justify_center().child(e.render(cx))
        } else {
            let axis = st.axis(CHAT_ESTIMATE, GAP);
            let mut built = Vec::new();
            let el = VirtualList::axis(list, axis).render(cx, |i, cx| {
                built.push(i);
                self.message(cx, i)
            });
            // Construídas agora sem medida: pede um quadro para ler o layout. Em repouso
            // nada falta medir e nada é pedido.
            if pending || built.iter().any(|&i| st.needs_measure(i)) {
                cx.request_animation_frame();
            }
            div().flex_1().min_h(0.0).flex_col().py(12.0).child(el.flex_1())
        };

        // Entrada: Enter envia, Shift+Enter quebra a linha.
        let (busy, disabled) = (st.is_busy(), self.disabled);
        let send = self.send.clone();
        let lens = self.lens.clone();
        let submit = Rc::new(move |v: &mut V, cx: &mut EventCx| {
            if disabled || lens(v).is_busy() {
                return;
            }
            if let Some(text) = lens(v).take_input() {
                lens(v).following.set(true);
                if let Some(f) = &send {
                    f(v, &text, cx);
                }
                cx.notify();
            }
        });
        let s1 = submit.clone();
        let mut input = TextArea::new(Self::input_id(id), &st.input, {
            let lens = self.lens.clone();
            move |v: &mut V| &mut lens(v).input
        })
        .rows(1)
        .max_rows(6)
        .submit_on_enter()
        .on_submit(move |v, _, cx| s1(v, cx));
        if let Some(p) = self.placeholder.clone() {
            input = input.placeholder(p);
        }
        let input = input.render(cx);
        let action = match (&self.stop, busy) {
            (Some(stop), true) => {
                let stop = stop.clone();
                Button::new(sub(id, "stop"), labels().stop).variant(Variant::Outline).on_click(move |v: &mut V, _, cx| stop(v, cx)).render(cx)
            }
            _ => Button::new(sub(id, "send"), labels().send)
                .disabled(busy || disabled || st.input.text().trim().is_empty())
                .on_click(move |v: &mut V, _, cx| submit(v, cx))
                .render(cx),
        };
        let footer = div().flex_row().items_end().gap(8.0).p(12.0).flex_shrink_0().child(div().flex_1().min_w(0.0).child(input)).child(action);

        // Ocupado sem texto chegando: os pontos ficam entre a conversa e a entrada (a resposta
        // vazia já mostra os dela).
        let dots = (busy && !st.messages().last().is_some_and(|m| m.streaming && m.parts().is_empty())).then(|| div().px(16.0).flex_shrink_0().child(self.typing(cx)));
        let footer = match self.accessory {
            Some(a) => div().flex_col().flex_shrink_0().child(footer).child(div().flex_row().items_center().px(12.0).pb(12.0).child(a)),
            None => footer,
        };
        div().flex_col().size_full().min_h(0.0).bg(t.background).child(body).children(dots).child(div().h(1.0).flex_shrink_0().bg(t.border)).child(footer)
    }
}

/// Resumo do que muda a altura de um item do app: textos e a forma da árvore. O estilo
/// fica de fora (`ChatState::entry_changed` cobre esse caso).
fn outline<V>(e: &Element<V>) -> u64 {
    fn walk<V>(e: &Element<V>, h: &mut DefaultHasher) {
        std::mem::discriminant(&e.kind).hash(h);
        if let Kind::Text(s) = &e.kind {
            s.hash(h);
        }
        e.children.len().hash(h);
        e.children.iter().for_each(|c| walk(c, h));
    }
    let mut h = DefaultHasher::new();
    walk(e, &mut h);
    h.finish()
}
