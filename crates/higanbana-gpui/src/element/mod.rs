//! Árvore de elementos descrita por `View::render` a cada reconstrução.
mod code;
mod flow;
mod selectable;
mod handlers;
mod id;
mod image_data;
mod interactive;
mod overlay;
mod text_field;

pub use code::{code_view, CodeColors, Decoration, DecorationKind, CODE_FONT};
pub(crate) use code::{CodeData, DEFAULT_PAGE};
pub use flow::{flow_view, FlowColors};
pub(crate) use flow::{attach_flow, FlowData, FlowHooks};
pub(crate) use selectable::{selectable_text, Shared as SelectableState};
pub use handlers::{
    CharHandler, ClickHandler, DismissHandler, HoverHandler, HoverStyle, KeyHandler, MouseEvent, PointerEvent,
    PointerHandler, StyleFn, VisibleHandler, WheelEvent,
};
pub use id::ElementId;
pub use image_data::{ImageData, ImageSource};
#[cfg(feature = "video")]
pub(crate) use image_data::ExternalImage;
pub use overlay::{overlay, Anchor, AnchorAlign, Overlay, Side};
pub use text_field::{text_field, CARET_BLINK_MS};

pub(crate) use handlers::Interactivity;
pub(crate) use overlay::OverlaySpec;
pub(crate) use text_field::FieldData;

use crate::cx::EventCx;
use crate::style::{Overflow, Style, Styled};
use std::borrow::Cow;

pub(crate) enum Kind<V> {
    Div,
    Text(Cow<'static, str>),
    Image(ImageSource),
    /// Ícone SVG registrado (ver `crate::icon`).
    Icon(&'static str),
    /// Polígono preenchido: pontos em frações (0–1) da própria caixa.
    Polygon(std::rc::Rc<[(f32, f32)]>, crate::color::Color),
    TextField(Box<FieldData>),
    /// Editor de código (ver `code_view`).
    Code(Box<CodeData>),
    /// Texto de várias linhas com quebra (ver `flow_view`).
    Flow(Box<FlowData>),
    /// Subárvore de `RenderCx::memo`: o único filho, ou nada se os nós antigos servem.
    Memo(Box<crate::tree::memo::MemoSpec>),
    /// Conteúdo (único filho) vai para a camada de overlays.
    Overlay(Box<OverlaySpec<V>>),
}

/// Elemento: div (com filhos), texto, imagem ou contêiner de rolagem.
pub struct Element<V> {
    pub(crate) kind: Kind<V>,
    pub(crate) style: Style,
    pub(crate) id: Option<ElementId>,
    pub(crate) hover: Option<HoverStyle>,
    pub(crate) on_click: Option<ClickHandler<V>>,
    pub(crate) interact: Option<Box<Interactivity<V>>>,
    pub(crate) motion: Option<Box<crate::live::Motion>>,
    pub(crate) children: Vec<Element<V>>,
}

pub(crate) fn element<V>(kind: Kind<V>, style: Style) -> Element<V> {
    Element { kind, style, id: None, hover: None, on_click: None, interact: None, motion: None, children: Vec::new() }
}

pub(crate) fn memo_element<V>(spec: crate::tree::memo::MemoSpec, content: Option<Element<V>>) -> Element<V> {
    let mut e = element(Kind::Memo(Box::new(spec)), Style::default());
    e.children.extend(content);
    e
}

/// Caixa flex vazia.
pub fn div<V>() -> Element<V> {
    element(Kind::Div, Style::default())
}

/// Texto; herda fonte/cor/tamanho dos ancestrais.
pub fn text<V>(content: impl Into<Cow<'static, str>>) -> Element<V> {
    element(Kind::Text(content.into()), Style::default())
}

/// Imagem; sem tamanho explícito usa o tamanho natural (proporção mantida).
pub fn img<V>(source: ImageSource) -> Element<V> {
    element(Kind::Image(source), Style::default())
}

/// Camada invisível que ocupa o pai e chama `f` uma vez (por construção da view)
/// quando o pai fica a menos de `margin` px da área visível. Ex.: pedir uma imagem
/// só quando ela vai aparecer.
pub fn on_visible<V>(margin: f32, f: impl FnOnce(&mut V, &mut crate::cx::EventCx) + 'static) -> Element<V> {
    let mut e = div().absolute().top(0.0).left(0.0).size_full();
    e.interact().on_visible = Some((margin, Box::new(f)));
    e
}

/// Polígono preenchido com `color`; `points` em frações (0–1) da própria caixa.
/// Rasterizado na CPU (cache por tamanho e forma); dê tamanho com `w`/`h` ou `absolute`.
pub fn polygon<V>(points: Vec<(f32, f32)>, color: crate::color::Color) -> Element<V> {
    element(Kind::Polygon(points.into(), color), Style::default())
}

/// Coluna com rolagem vertical; o deslocamento persiste pelo `id` entre reconstruções.
pub fn scroll<V>(id: impl Into<ElementId>) -> Element<V> {
    let mut e = div().flex_col().id(id);
    e.style.overflow = Overflow::Scroll;
    e
}

/// Linha com rolagem horizontal (roda com Shift, ou roda horizontal do touchpad).
pub fn scroll_x<V>(id: impl Into<ElementId>) -> Element<V> {
    let mut e = div().flex_row().id(id);
    e.style.overflow = Overflow::ScrollX;
    e
}

/// Coluna com rolagem nos dois eixos (planilhas, canvas grandes). A roda vertical rola
/// em y, a horizontal (ou Shift + roda) em x; os dois deslocamentos persistem pelo `id`.
pub fn scroll_xy<V>(id: impl Into<ElementId>) -> Element<V> {
    let mut e = div().flex_col().id(id);
    e.style.overflow = Overflow::ScrollXY;
    e
}

impl<V> Element<V> {
    /// Identidade estável (estado de rolagem, hover) entre reconstruções.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn child(mut self, child: impl Into<Element<V>>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children<E: Into<Element<V>>>(mut self, iter: impl IntoIterator<Item = E>) -> Self {
        self.children.extend(iter.into_iter().map(Into::into));
        self
    }

    /// Estilo aplicado enquanto o mouse está sobre o elemento (sem relayout).
    pub fn hover(mut self, f: impl Fn(Style) -> Style + 'static) -> Self {
        self.hover = Some(Box::new(f));
        self
    }

    /// Clique = botão desce e sobe sobre o mesmo elemento. Com foco, Enter/Espaço
    /// não tratados também disparam o clique.
    pub fn on_click(mut self, f: impl Fn(&mut V, &MouseEvent, &mut EventCx) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    /// Aplica `f` só quando `cond` é verdadeiro (encadeamento condicional).
    pub fn when(self, cond: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if cond { f(self) } else { self }
    }

    /// Aplica `f` com o valor quando `opt` é `Some`.
    pub fn when_some<T>(self, opt: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self {
        match opt {
            Some(v) => f(self, v),
            None => self,
        }
    }

    pub fn style(&self) -> &Style {
        &self.style
    }
}

impl<V> Styled for Element<V> {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<V> From<&'static str> for Element<V> {
    fn from(s: &'static str) -> Self {
        text(s)
    }
}

impl<V> From<String> for Element<V> {
    fn from(s: String) -> Self {
        text(s)
    }
}
