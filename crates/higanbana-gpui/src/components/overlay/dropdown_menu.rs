//! Menu suspenso: um gatilho que abre um [`ContextMenu`](super::ContextMenu) preso
//! abaixo dele (vira para cima se não couber). Mesmos itens, submenus e teclado do
//! menu de contexto; o gatilho abre com clique, ↓, Enter ou Espaço.
use super::common::Lens;
use super::context_menu::{layers, ContextMenu, MenuOpts};
use super::menu_state::{MenuItem, MenuState};
use crate::components::basic::Component;
use crate::cx::RenderCx;
use crate::element::{div, Anchor, AnchorAlign, Element, ElementId};
use crate::input::Key;
use crate::style::Styled;
use std::rc::Rc;

/// `DropdownMenu::new("ordem", &v.menu, |v| &mut v.menu, botao).item(MenuItem::radio("Nome", true, f))`.
pub struct DropdownMenu<V> {
    id: ElementId,
    state: MenuState,
    lens: Lens<V, MenuState>,
    trigger: Element<V>,
    align: AnchorAlign,
    items: Vec<MenuItem<V>>,
    opts: MenuOpts,
}

impl<V: 'static> DropdownMenu<V> {
    pub fn new(id: impl Into<ElementId>, state: &MenuState, lens: impl Fn(&mut V) -> &mut MenuState + 'static, trigger: impl Into<Element<V>>) -> Self {
        DropdownMenu { id: id.into(), state: state.clone(), lens: Rc::new(lens), trigger: trigger.into(), align: AnchorAlign::Start, items: Vec::new(), opts: MenuOpts { min_width: 128.0, max_height: None } }
    }

    /// Alinhamento do menu sob o gatilho (`End` = borda direita com a do gatilho).
    pub fn align(mut self, a: AnchorAlign) -> Self {
        self.align = a;
        self
    }

    pub fn item(mut self, item: MenuItem<V>) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = MenuItem<V>>) -> Self {
        self.items.extend(items);
        self
    }

    pub fn min_width(mut self, w: f32) -> Self {
        self.opts.min_width = w;
        self
    }

    /// Rola a lista acima desta altura.
    pub fn max_height(mut self, h: f32) -> Self {
        self.opts.max_height = Some(h);
        self
    }

    /// Id do item `i` da raiz (submenus: `ContextMenu::item_id(id, nível, i)`).
    pub fn item_id(id: impl Into<ElementId>, i: usize) -> ElementId {
        ContextMenu::<V>::item_id(id, 0, i)
    }
}

impl<V: 'static> Component<V> for DropdownMenu<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let id = self.id;
        let anchor = Anchor::below(id).align(self.align);
        let (lc, lk) = (self.lens.clone(), self.lens.clone());
        let items: Rc<[MenuItem<V>]> = self.items.into();
        let ik = items.clone();
        let trigger = div()
            .track_focus(id)
            .cursor_pointer()
            .child(self.trigger)
            .on_click(move |v: &mut V, _, cx| {
                let st = lc(v);
                if st.is_open() { st.close() } else { st.open_with(anchor) }
                cx.notify();
            })
            .on_key_down(move |v: &mut V, ev, cx| {
                let st = lk(v);
                if st.is_open() || !matches!(ev.key, Key::Down | Key::Enter | Key::Space) {
                    return;
                }
                st.open_with(anchor);
                st.key(Key::Down, &ik);
                cx.notify();
                cx.stop_propagation();
            });
        trigger.children(layers(cx, id, &self.state, &self.lens, items, self.opts))
    }
}
