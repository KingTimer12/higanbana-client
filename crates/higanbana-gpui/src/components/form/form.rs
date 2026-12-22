//! Form, FormSection e Field: rótulo em cima ou à esquerda, obrigatório, descrição e erro;
//! seções recolhíveis com altura animada (medida, já que aqui não há virtualização);
//! Enter num campo de uma linha envia (`on_submit`); `FormState::focus_first_invalid`
//! leva o foco ao primeiro campo com erro.
use crate::anim::Transition;
use crate::components::basic::Component;
use crate::components::overlay::common::sub;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, on_visible, text, Element, ElementId};
use crate::input::Key;
use crate::style::Styled;
use crate::theme::Theme;
use std::borrow::Cow;
use std::rc::Rc;

/// Mola da altura das seções.
pub const SECTION_COLLAPSE: Transition = Transition::spring(300.0, 30.0);

/// Onde fica o rótulo do campo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabelPosition {
    #[default]
    Top,
    /// À esquerda, numa coluna de largura fixa (`Form::label_width`).
    Left,
}

/// Estado do formulário na view: hoje só o pedido de foco no primeiro inválido.
#[derive(Debug, Default)]
pub struct FormState {
    focus_invalid: bool,
}

impl FormState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pede foco no primeiro campo com `error` (na ordem do formulário). Vale no próximo
    /// render, então pode ser chamado logo depois de validar, no mesmo handler. Se o campo
    /// está numa seção recolhida, a seção é aberta pelo `on_toggle` dela antes.
    pub fn focus_first_invalid(&mut self, cx: &mut EventCx) {
        self.focus_invalid = true;
        cx.notify();
    }

    /// Há pedido de foco pendente?
    pub fn focus_pending(&self) -> bool {
        self.focus_invalid
    }
}

/// Primeiro `(id, inválido)` inválido com id (lógica pura de `focus_first_invalid`).
pub fn first_invalid(fields: impl IntoIterator<Item = (Option<ElementId>, bool)>) -> Option<ElementId> {
    fields.into_iter().find_map(|(id, bad)| if bad { id } else { None })
}

/// Um campo: rótulo, controle, descrição e erro. Também renderiza sozinho.
///
/// ```ignore
/// Field::new("E-mail", Input::new("email", &v.email, lens).render(cx))
///     .control_id("email").required(true).error(v.email_err.clone())
/// ```
pub struct Field<V> {
    label: Cow<'static, str>,
    control: Element<V>,
    control_id: Option<ElementId>,
    required: bool,
    description: Option<Cow<'static, str>>,
    error: Option<Cow<'static, str>>,
    position: Option<LabelPosition>,
    label_width: Option<f32>,
    span: Span,
}

/// Quanto o campo ocupa numa linha (`Form::row`).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Span {
    /// Parte da sobra, proporcional ao peso.
    Weight(f32),
    /// Largura fixa em px.
    Width(f32),
}

impl<V: 'static> Field<V> {
    pub fn new(label: impl Into<Cow<'static, str>>, control: impl Into<Element<V>>) -> Self {
        Self { label: label.into(), control: control.into(), control_id: None, required: false, description: None, error: None, position: None, label_width: None, span: Span::Weight(1.0) }
    }

    /// Peso do campo numa `row` (padrão 1): com 3 e 1, o primeiro fica com três quartos da
    /// sobra. Fora de uma linha não faz nada.
    pub fn weight(mut self, w: f32) -> Self {
        self.span = Span::Weight(w.max(0.0));
        self
    }

    /// Largura fixa do campo numa `row`, em px (ex.: a porta ao lado do host).
    pub fn width(mut self, px: f32) -> Self {
        self.span = Span::Width(px);
        self
    }

    /// Id focável do controle: clique no rótulo foca e `focus_first_invalid` o encontra.
    pub fn control_id(mut self, id: impl Into<ElementId>) -> Self {
        self.control_id = Some(id.into());
        self
    }

    /// Asterisco vermelho depois do rótulo.
    pub fn required(mut self, r: bool) -> Self {
        self.required = r;
        self
    }

    /// Ajuda abaixo do controle (some quando há erro).
    pub fn description(mut self, d: impl Into<Cow<'static, str>>) -> Self {
        self.description = Some(d.into());
        self
    }

    /// Mensagem de erro (vermelha) abaixo do controle; `None` = válido.
    pub fn error<S: Into<Cow<'static, str>>>(mut self, e: Option<S>) -> Self {
        self.error = e.map(Into::into);
        self
    }

    /// Posição do rótulo só deste campo (senão vale a do `Form`).
    pub fn label_position(mut self, p: LabelPosition) -> Self {
        self.position = Some(p);
        self
    }

    /// Largura da coluna do rótulo à esquerda (padrão 160).
    pub fn label_width(mut self, w: f32) -> Self {
        self.label_width = Some(w);
        self
    }

    pub fn is_invalid(&self) -> bool {
        self.error.is_some()
    }

    /// `label_width` `None` = o rótulo à esquerda tem a largura do próprio texto.
    fn build(self, theme: &Theme, position: LabelPosition, label_width: Option<f32>) -> Element<V> {
        let position = self.position.unwrap_or(position);
        let label_width = self.label_width.or(label_width);
        let target = self.control_id;
        let mut label = div()
            .items_center()
            .gap(2.0)
            .text_size(theme.typography.sm)
            .font_weight(500)
            .text_color(if self.error.is_some() { theme.destructive } else { theme.foreground })
            .child(text(self.label))
            .when(self.required, |e| e.child(text("*").text_color(theme.destructive)));
        if let Some(id) = target {
            label = label.on_click(move |_: &mut V, _, cx| cx.focus(id));
        }
        let note = match (self.error, self.description) {
            (Some(e), _) => Some(text(e).text_size(theme.typography.xs).text_color(theme.destructive)),
            (None, Some(d)) => Some(text(d).text_size(theme.typography.xs).text_color(theme.muted_foreground)),
            _ => None,
        };
        let control = div().flex_col().gap(6.0).w_full().min_w(0.0).child(self.control).children(note);
        match position {
            LabelPosition::Top => div().flex_col().gap(8.0).w_full().child(label).child(control),
            LabelPosition::Left => div().w_full().gap(16.0).child(label.when_some(label_width, |e, w| e.w(w)).flex_shrink_0().h(36.0)).child(control),
        }
    }
}

impl<V: 'static> Component<V> for Field<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        self.build(cx.theme(), LabelPosition::Top, Some(160.0))
    }
}

type ToggleFn<V> = Rc<dyn Fn(&mut V, bool, &mut EventCx)>;
type SubmitFn<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;

/// Peça de um formulário ou seção.
enum Item<V> {
    Field(Field<V>),
    /// Campos lado a lado.
    Row(Vec<Field<V>>),
    Section(FormSection<V>),
    Other(Element<V>),
}

/// Grupo com título; recolhível com `.collapsible(aberta, on_toggle)`.
pub struct FormSection<V> {
    id: ElementId,
    title: Cow<'static, str>,
    description: Option<Cow<'static, str>>,
    items: Vec<Item<V>>,
    toggle: Option<(bool, ToggleFn<V>)>,
}

impl<V: 'static> FormSection<V> {
    pub fn new(id: impl Into<ElementId>, title: impl Into<Cow<'static, str>>) -> Self {
        Self { id: id.into(), title: title.into(), description: None, items: Vec::new(), toggle: None }
    }

    pub fn description(mut self, d: impl Into<Cow<'static, str>>) -> Self {
        self.description = Some(d.into());
        self
    }

    pub fn field(mut self, f: Field<V>) -> Self {
        self.items.push(Item::Field(f));
        self
    }

    /// Ver [`Form::row`].
    pub fn row(mut self, fields: impl IntoIterator<Item = Field<V>>) -> Self {
        self.items.push(Item::Row(fields.into_iter().collect()));
        self
    }

    /// Conteúdo livre entre os campos.
    pub fn child(mut self, e: impl Into<Element<V>>) -> Self {
        self.items.push(Item::Other(e.into()));
        self
    }

    /// Cabeçalho clicável que abre/fecha (estado `open` na view).
    pub fn collapsible(mut self, open: bool, on_toggle: impl Fn(&mut V, bool, &mut EventCx) + 'static) -> Self {
        self.toggle = Some((open, Rc::new(on_toggle)));
        self
    }

    /// Id do cabeçalho clicável.
    pub fn header_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "cabecalho")
    }

    /// Id do conteúdo medido (a caixa que anima a altura fica em volta dele).
    pub fn body_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "corpo")
    }

    /// Id do recorte que anima a altura.
    pub fn clip_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "recorte")
    }

    fn is_open(&self) -> bool {
        self.toggle.as_ref().is_none_or(|(o, _)| *o)
    }
}

/// Opções que descem do `Form` para os campos.
#[derive(Clone, Copy)]
struct Layout {
    position: LabelPosition,
    label_width: f32,
    gap: f32,
}

fn build_items<V: 'static>(items: Vec<Item<V>>, lay: Layout, cx: &mut RenderCx<'_, V>) -> Vec<Element<V>> {
    items
        .into_iter()
        .map(|it| match it {
            Item::Field(f) => f.build(cx.theme(), lay.position, Some(lay.label_width)),
            Item::Row(fields) => build_row(fields, lay, cx.theme()),
            Item::Section(s) => build_section(s, lay, cx),
            Item::Other(e) => e,
        })
        .collect()
}

fn build_row<V: 'static>(fields: Vec<Field<V>>, lay: Layout, theme: &Theme) -> Element<V> {
    // Alinhada em cima: o erro de um campo não desloca os vizinhos.
    div().w_full().items_start().gap(lay.gap).children(fields.into_iter().enumerate().map(|(i, f)| {
        let span = f.span;
        // Com rótulo à esquerda, só o primeiro segue a coluna do formulário.
        let e = f.build(theme, lay.position, (i == 0).then_some(lay.label_width));
        match span {
            Span::Weight(w) => div().flex_1().with(|s| s.flex_grow = w).min_w(0.0).child(e),
            Span::Width(px) => div().w(px).flex_shrink_0().child(e),
        }
    }))
}

fn build_section<V: 'static>(s: FormSection<V>, lay: Layout, cx: &mut RenderCx<'_, V>) -> Element<V> {
    let t = cx.theme();
    let id = s.id;
    let open = s.is_open();
    let mut header = div()
        .id(FormSection::<V>::header_id(id))
        .w_full()
        .items_center()
        .gap(8.0)
        .child(text(s.title.clone()).text_size(t.typography.base).font_weight(600).text_color(t.foreground));
    if let Some((open, f)) = s.toggle.clone() {
        let muted = t.muted_foreground;
        header = div()
            .id(FormSection::<V>::header_id(id))
            .track_focus(FormSection::<V>::header_id(id))
            .w_full()
            .items_center()
            .gap(6.0)
            .cursor_pointer()
            .child(crate::icon::icon(if open { "chevron-down" } else { "chevron-right" }).size(16.0).text_color(muted))
            .child(text(s.title.clone()).text_size(t.typography.base).font_weight(600).text_color(t.foreground))
            .on_click(move |v: &mut V, _, cx| {
                f(v, !open, cx);
                cx.notify();
            });
    }
    let desc = s.description.clone().map(|d| text(d).text_size(t.typography.sm).text_color(t.muted_foreground));
    let head = div().flex_col().gap(4.0).w_full().child(header).children(desc);
    // Altura: 0..1 animado; nas pontas não há caixa de altura fixa (o conteúdo manda).
    let p = if s.toggle.is_some() { cx.animate(FormSection::<V>::clip_id(id), if open { 1.0 } else { 0.0 }, SECTION_COLLAPSE) } else { 1.0 };
    let collapsed = !open && p <= 0.001;
    let mut root = div().id(id).flex_col().gap(12.0).w_full().child(head);
    if collapsed {
        return root;
    }
    let measured = cx.bounds(FormSection::<V>::body_id(id)).map(|r| r.size.height);
    let body = div().id(FormSection::<V>::body_id(id)).track_bounds().flex_col().gap(lay.gap).w_full().flex_shrink_0().children(build_items(s.items, lay, cx));
    let settled = open && p >= 0.999;
    root = root.child(if settled {
        body
    } else {
        if measured.is_none() {
            cx.request_animation_frame();
        }
        let h = (p.clamp(0.0, 1.0) * measured.unwrap_or(0.0)).max(0.0);
        div().id(FormSection::<V>::clip_id(id)).w_full().h(h).flex_shrink_0().overflow_hidden().flex_col().child(body)
    });
    root
}

/// `Form::new("conexao", &v.form, |v: &mut App| &mut v.form).field(..).section(..).on_submit(..)`.
pub struct Form<'a, V> {
    id: ElementId,
    state: &'a FormState,
    lens: Rc<dyn Fn(&mut V) -> &mut FormState>,
    items: Vec<Item<V>>,
    layout: Layout,
    on_submit: Option<SubmitFn<V>>,
}

impl<'a, V: 'static> Form<'a, V> {
    pub fn new(id: impl Into<ElementId>, state: &'a FormState, lens: impl Fn(&mut V) -> &mut FormState + 'static) -> Self {
        Self {
            id: id.into(),
            state,
            lens: Rc::new(lens),
            items: Vec::new(),
            layout: Layout { position: LabelPosition::Top, label_width: 160.0, gap: 16.0 },
            on_submit: None,
        }
    }

    pub fn field(mut self, f: Field<V>) -> Self {
        self.items.push(Item::Field(f));
        self
    }

    /// Campos lado a lado, na ordem dada (a mesma do Tab e de `focus_first_invalid`):
    /// `.row([Field::new("Host", host), Field::new("Porta", port).width(96.0)])`. Dividem a
    /// largura por igual, salvo `Field::weight`/`Field::width`.
    pub fn row(mut self, fields: impl IntoIterator<Item = Field<V>>) -> Self {
        self.items.push(Item::Row(fields.into_iter().collect()));
        self
    }

    pub fn section(mut self, s: FormSection<V>) -> Self {
        self.items.push(Item::Section(s));
        self
    }

    /// Conteúdo livre (ex.: `Callout`, linha de botões).
    pub fn child(mut self, e: impl Into<Element<V>>) -> Self {
        self.items.push(Item::Other(e.into()));
        self
    }

    /// Posição padrão dos rótulos (padrão `Top`).
    pub fn label_position(mut self, p: LabelPosition) -> Self {
        self.layout.position = p;
        self
    }

    /// Largura da coluna de rótulos com `LabelPosition::Left` (padrão 160).
    pub fn label_width(mut self, w: f32) -> Self {
        self.layout.label_width = w;
        self
    }

    /// Espaço entre campos (padrão 16).
    pub fn gap(mut self, g: f32) -> Self {
        self.layout.gap = g;
        self
    }

    /// Enter num campo de texto de uma linha (sem `on_submit` próprio) envia.
    pub fn on_submit(mut self, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    /// Ver [`FormState::focus_first_invalid`].
    pub fn focus_first_invalid(state: &mut FormState, cx: &mut EventCx) {
        state.focus_first_invalid(cx);
    }
}

/// Primeiro campo inválido: id do controle e, se estiver numa seção recolhida, o toggle dela.
fn find_invalid<V: 'static>(items: &[Item<V>]) -> Option<(ElementId, Option<ToggleFn<V>>)> {
    for it in items {
        match it {
            Item::Field(f) => {
                if let Some(id) = first_invalid([(f.control_id, f.is_invalid())]) {
                    return Some((id, None));
                }
            }
            Item::Row(fields) => {
                if let Some(id) = first_invalid(fields.iter().map(|f| (f.control_id, f.is_invalid()))) {
                    return Some((id, None));
                }
            }
            Item::Section(s) => {
                if let Some((id, inner)) = find_invalid(&s.items) {
                    let toggle = match &s.toggle {
                        Some((false, f)) => Some(f.clone()),
                        _ => inner,
                    };
                    return Some((id, toggle));
                }
            }
            Item::Other(_) => {}
        }
    }
    None
}

impl<V: 'static> Component<V> for Form<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let pending = self.state.focus_invalid.then(|| find_invalid(&self.items));
        let items = build_items(self.items, self.layout, cx);
        let mut root = div().id(self.id).relative().flex_col().gap(self.layout.gap + 8.0).w_full().children(items);
        if let Some(found) = pending {
            let lens = self.lens.clone();
            // Roda depois deste render, com o campo já na árvore.
            root = root.child(on_visible(1.0e6, move |v: &mut V, cx| match found {
                Some((_, Some(open))) => {
                    open(v, true, cx);
                    cx.notify();
                }
                Some((id, None)) => {
                    lens(v).focus_invalid = false;
                    cx.focus(id);
                    cx.notify();
                }
                None => lens(v).focus_invalid = false,
            }));
        }
        if let Some(f) = self.on_submit {
            root = root.on_key_down(move |v: &mut V, ev, cx| {
                if ev.key == Key::Enter && cx.field_enter {
                    cx.field_enter = false;
                    f(v, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            });
        }
        root
    }
}
