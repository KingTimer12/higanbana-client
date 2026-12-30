//! Dialog (shadcn): modal centralizado com fundo escurecido, título, descrição,
//! conteúdo, rodapé e botão "×". Escape, clique fora e "×" pedem fechamento.
//!
//! Cabeçalho e rodapé ficam fixos; o corpo rola (`scroll`) quando o painel passa da
//! altura máxima (a da viewport menos uma margem). Diálogos empilham: o Escape fecha só
//! o do topo (`dismiss_top`), o foco fica preso no do topo e volta ao de baixo ao fechar.
//! Entrada: fundo com fade e conteúdo com escala 0,95 → 1 em mola (`reduce_motion` vale).
//! Saída: o inverso, com o último conteúdo desenhado e sem responder a clique nem tecla, mesmo
//! que o app já tenha zerado o estado. Para isso o app continua montando o `Dialog` com
//! `open: false` (o corpo pode vir vazio); quem deixa de montá-lo perde só a animação.
use crate::components::basic::{Button, Component, Spinner};
use super::common::{close_button, nothing, panel, presence, sub, OnChange};
use crate::anim::Transition;
use crate::color::rgba;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, overlay, scroll, text, Anchor, Element, ElementId};
use crate::style::Styled;
use std::borrow::Cow;
use std::rc::Rc;

/// Diálogo modal. `open` vem da view; mudanças chegam por `on_open_change`.
pub struct Dialog<V> {
    id: ElementId,
    open: bool,
    on_open_change: Option<OnChange<V, bool>>,
    title: Option<Cow<'static, str>>,
    description: Option<Cow<'static, str>>,
    body: Vec<Element<V>>,
    footer: Vec<Element<V>>,
    footer_start: Vec<Element<V>>,
    secondary: Vec<Button<V>>,
    initial_focus: Option<ElementId>,
    cancel: Option<Button<V>>,
    primary: Option<Button<V>>,
    width: f32,
    size: Option<DialogSize>,
    busy: bool,
    kit: bool,
    blur: bool,
}

/// Largura do diálogo (shadcn `max-w-*`). `Full` ocupa a janela menos [`DIALOG_MARGIN`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DialogSize {
    /// 384 px (`max-w-sm`): confirmações curtas.
    Sm,
    /// 512 px (`max-w-lg`): o padrão.
    #[default]
    Md,
    /// 672 px (`max-w-2xl`).
    Lg,
    /// 896 px (`max-w-4xl`).
    Xl,
    /// Janela inteira menos a margem, em largura e altura.
    Full,
}

impl DialogSize {
    /// Largura em px; `None` para `Full` (depende da viewport).
    pub fn width(self) -> Option<f32> {
        match self {
            DialogSize::Sm => Some(384.0),
            DialogSize::Md => Some(512.0),
            DialogSize::Lg => Some(672.0),
            DialogSize::Xl => Some(896.0),
            DialogSize::Full => None,
        }
    }
}

/// Folga que o overlay já guarda da borda da janela.
const OVERLAY_EDGE: f32 = 4.0;
/// Distância mínima entre o painel e cada borda da janela (altura máxima e `Full`).
pub const DIALOG_MARGIN: f32 = 16.0;
/// Mola da escala de entrada do conteúdo (0,95 → 1).
const SCALE_SPRING: Transition = Transition::spring(300.0, 26.0);
/// Escala do conteúdo fechado (ponto de partida da entrada).
const SCALE_FROM: f32 = 0.95;

impl<V: 'static> Dialog<V> {
    pub fn new(id: impl Into<ElementId>, open: bool) -> Self {
        let id = id.into();
        Self { id, open, on_open_change: None, title: None, description: None, body: Vec::new(), footer: Vec::new(), footer_start: Vec::new(), secondary: Vec::new(), initial_focus: None, cancel: None, primary: None, width: 512.0, size: None, busy: false, kit: false, blur: false }
    }

    /// Id do corpo rolável (para `scroll_to`/`scroll_offset`).
    pub fn body_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "corpo")
    }

    /// Id do botão "×" (recebe o foco quando o diálogo abre, salvo `initial_focus`).
    pub fn close_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "fechar")
    }

    /// Ajuda para o handler que abre o diálogo: pede a reconstrução. O foco entra
    /// sozinho (`autofocus` do overlay) e volta para onde estava ao fechar.
    pub fn open(cx: &mut EventCx, _id: impl Into<ElementId>) {
        cx.notify();
    }

    pub fn title(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.title = Some(t.into());
        self
    }

    /// Texto secundário abaixo do título (`muted_foreground`).
    pub fn description(mut self, d: impl Into<Cow<'static, str>>) -> Self {
        self.description = Some(d.into());
        self
    }

    /// Conteúdo principal (empilhado em coluna).
    pub fn child(mut self, e: impl Into<Element<V>>) -> Self {
        self.body.push(e.into());
        self
    }

    /// Ações do rodapé (alinhadas à direita).
    pub fn footer(mut self, e: impl Into<Element<V>>) -> Self {
        self.footer.push(e.into());
        self
    }

    /// Conteúdo do lado esquerdo do rodapé (ex.: um aviso, uma caixa de seleção).
    pub fn footer_start(mut self, e: impl Into<Element<V>>) -> Self {
        self.footer_start.push(e.into());
        self
    }

    /// Botão do lado esquerdo do rodapé (ex.: "Testar"), depois de `footer_start`. Pode repetir.
    pub fn secondary(mut self, b: Button<V>) -> Self {
        self.secondary.push(b);
        self
    }

    /// Elemento focado ao abrir, no lugar do botão "×": em geral o primeiro campo. Precisa estar
    /// no diálogo e aceitar foco.
    pub fn initial_focus(mut self, id: impl Into<ElementId>) -> Self {
        self.initial_focus = Some(id.into());
        self
    }

    /// Botão secundário do rodapé (ex.: "Cancelar"), depois das ações de `footer`.
    pub fn cancel(mut self, b: Button<V>) -> Self {
        self.cancel = Some(b);
        self
    }

    /// Botão primário do rodapé (o último à direita); ganha spinner com `busy`.
    pub fn primary(mut self, b: Button<V>) -> Self {
        self.primary = Some(b);
        self
    }

    /// Ocupado (salvando...): desabilita o rodapé inteiro e o "×", põe um spinner no
    /// primário e ignora Escape e clique fora até terminar.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// Largura por tamanho nomeado (substitui `width`).
    pub fn size(mut self, s: DialogSize) -> Self {
        self.size = Some(s);
        self
    }

    /// Painel de fundo desfocado: o que está atrás aparece borrado sob a tinta `background`
    /// (shader com `backdrop_blur`, ver `overlay::frost`). Sem a feature `shaders` fica o fundo sólido.
    pub fn backdrop_blur(mut self, on: bool) -> Self {
        self.blur = on;
        self
    }

    /// Visual do gpui-kit: abre a 1/10 da altura (não no centro), padding 16 e título menor.
    pub fn kit(mut self) -> Self {
        self.kit = true;
        self
    }

    /// Largura do painel em px (padrão 512, `max-w-lg`); prefira [`Dialog::size`].
    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }

    /// Chamado com `false` no Escape, clique fora ou "×".
    pub fn on_open_change(mut self, f: impl Fn(&mut V, bool, &mut EventCx) + 'static) -> Self {
        self.on_open_change = Some(Rc::new(f));
        self
    }

}

impl<V: 'static> Component<V> for Dialog<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = presence(cx, self.id, self.open);
        if t <= 0.001 {
            return nothing();
        }
        let scale = cx.animate_from(sub(self.id, "escala"), SCALE_FROM, if self.open { 1.0 } else { SCALE_FROM }, SCALE_SPRING);
        let theme = cx.theme();
        let ring = cx.focus().visible;
        let vp = cx.viewport();
        let busy = self.busy;
        let change = self.on_open_change;
        let close = move |v: &mut V, cx: &mut EventCx| {
            if let Some(f) = &change {
                f(v, false, cx);
            }
            cx.notify();
        };
        let focus = self.initial_focus.unwrap_or_else(|| Self::close_id(self.id));
        let close_btn = {
            let close = close.clone();
            close_button(Self::close_id(self.id), theme, ring)
                .on_click(move |v, _, cx| close(v, cx))
                .when(busy, |e| e.opacity(0.5).disabled(true))
        };
        let mut header = div().flex_col().flex_shrink_0().gap(6.0).pr(24.0);
        if let Some(title) = self.title {
            let size = if self.kit { theme.typography.base } else { theme.typography.lg };
            header = header.child(text(title).text_size(size).font_weight(600).text_color(theme.foreground));
        }
        if let Some(d) = self.description {
            header = header.child(text(d).text_color(theme.muted_foreground));
        }
        // Altura máxima: viewport menos margens (no kit, menos também o recuo do topo).
        let top = if self.kit { (vp.height / 10.0 - OVERLAY_EDGE).max(0.0) } else { 0.0 };
        let max_h = (vp.height - top - 2.0 * DIALOG_MARGIN).max(0.0);
        let full = self.size == Some(DialogSize::Full);
        let width = match self.size {
            Some(DialogSize::Full) => (vp.width - 2.0 * DIALOG_MARGIN).max(0.0),
            Some(s) => s.width().unwrap_or(self.width).min((vp.width - 2.0 * DIALOG_MARGIN).max(0.0)),
            None => self.width,
        };
        let pad = if self.kit { 16.0 } else { 24.0 };
        let body = scroll(Self::body_id(self.id)).min_h(0.0).gap(16.0).when(full, |e| e.flex_grow()).children(self.body);
        let mut p = panel(theme)
            .id(self.id)
            .relative()
            .w(width)
            .max_h(max_h)
            .when(full, |e| e.h(max_h))
            .p(pad)
            .gap(16.0)
            .bg(theme.background)
            .opacity(t)
            .scale(scale)
            .child(header)
            .child(body);
        p = super::frost::frosted(p, theme.background, self.blur);
        let has_start = !self.footer_start.is_empty() || !self.secondary.is_empty();
        let has_footer = has_start || !self.footer.is_empty() || self.cancel.is_some() || self.primary.is_some();
        if has_footer {
            let side = |items: Vec<Element<V>>| {
                (!items.is_empty()).then(|| div().gap(8.0).children(items).when(busy, |e| e.opacity(0.5).disabled(true)))
            };
            let start = side(self.footer_start).map(|e| e.items_center());
            let secondary: Vec<_> = self
                .secondary
                .into_iter()
                .map(|b| {
                    let off = busy || b.is_disabled();
                    b.disabled(off).render(cx)
                })
                .collect();
            // Empurra o resto para a direita.
            let spacer = has_start.then(|| div().flex_grow());
            let custom = side(self.footer);
            let cancel = self.cancel.map(|b| {
                let off = busy || b.is_disabled();
                b.disabled(off).render(cx)
            });
            let spinner = busy.then(|| Spinner::new(sub(self.id, "ocupado")).size(14.0).render(cx));
            let primary = self.primary.map(|b| {
                let off = busy || b.is_disabled();
                let b = b.disabled(off);
                match spinner {
                    Some(s) => b.icon(s),
                    None => b,
                }
                .render(cx)
            });
            p = p.child(div().flex_shrink_0().justify_end().gap(8.0).children(start).children(secondary).children(spacer).children(custom).children(cancel).children(primary));
        }
        p = p.child(div().absolute().top(16.0).right(16.0).child(close_btn));
        // Embrulhado: a raiz do overlay tem o `max_h` trocado pelo da janela, o painel não.
        let (anchor, p) = if self.kit { (Anchor::window(0.5, 0.0), div().pt(top).child(p)) } else { (Anchor::center(), div().child(p)) };
        let o = overlay(anchor, p).backdrop(rgba(0x0000_00cc).fade(t)).exit(self.id, !self.open);
        // Fechando: sem modal nem dismiss, só a animação de saída do último conteúdo.
        if !self.open {
            return o.into();
        }
        // Ocupado: continua modal, mas Escape e clique fora não fecham.
        o.modal()
            .autofocus(focus)
            .on_dismiss(move |v, cx| {
                if !busy {
                    close(v, cx)
                }
            })
            .into()
    }
}
