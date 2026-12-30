//! FileField: caminho de arquivo num `Input` + botão "Procurar…" que chama o app
//! (ele abre o seletor do SO e grava o caminho). Também aceita arquivo solto do SO
//! (Explorer/Finder): o primeiro caminho vai para o campo e chega em `on_change`/`on_drop`.
use crate::labels::labels;
use super::input::Input;
use crate::components::basic::{Button, Component};
use crate::components::overlay::common::sub;
use crate::components::Variant;
use crate::cx::{EventCx, RenderCx, Responder};
use crate::element::{div, Element, ElementId};
use crate::style::{pct, Length, Styled};
use crate::text_input::TextInputState;
use std::borrow::Cow;
use std::path::PathBuf;
use std::rc::Rc;

type BrowseFn<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;
type BrowseAsyncFn<V> = Rc<dyn Fn(&mut V, Responder<Option<PathBuf>>, &mut EventCx)>;
type EditFn<V> = Rc<dyn Fn(&mut V, &str, &mut EventCx)>;
type DropFn<V> = Rc<dyn Fn(&mut V, &[std::path::PathBuf], &mut EventCx)>;

/// `FileField::new("cert", &v.cert, |v: &mut App| &mut v.cert).on_browse(|v, cx| v.escolher(cx))`.
pub struct FileField<'a, V, L> {
    id: ElementId,
    state: &'a TextInputState,
    lens: L,
    placeholder: Option<Cow<'static, str>>,
    button: Cow<'static, str>,
    width: Length,
    disabled: bool,
    invalid: bool,
    folder: bool,
    on_browse: Option<BrowseFn<V>>,
    on_browse_async: Option<BrowseAsyncFn<V>>,
    on_change: Option<EditFn<V>>,
    on_drop: Option<DropFn<V>>,
}

impl<'a, V: 'static, L> FileField<'a, V, L>
where
    L: Fn(&mut V) -> &mut TextInputState + Clone + 'static,
{
    pub fn new(id: impl Into<ElementId>, state: &'a TextInputState, lens: L) -> Self {
        Self {
            id: id.into(),
            state,
            lens,
            placeholder: None,
            button: Cow::Borrowed(labels().browse),
            width: pct(100.0),
            disabled: false,
            invalid: false,
            folder: false,
            on_browse: None,
            on_browse_async: None,
            on_change: None,
            on_drop: None,
        }
    }

    pub fn placeholder(mut self, p: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = Some(p.into());
        self
    }

    /// Rótulo do botão (padrão "Procurar…").
    pub fn button_label(mut self, l: impl Into<Cow<'static, str>>) -> Self {
        self.button = l.into();
        self
    }

    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = w.into();
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    pub fn invalid(mut self, i: bool) -> Self {
        self.invalid = i;
        self
    }

    /// O campo é de uma pasta: ícone de pasta no botão e, de um arquivo solto do SO, vai para o
    /// campo a pasta que o contém. O seletor é do app: em `on_browse`, abra o de pastas.
    pub fn folder(mut self) -> Self {
        self.folder = true;
        self
    }

    /// Como `on_browse`, sem travar a janela enquanto o seletor está aberto: o app recebe um
    /// [`Responder`] e responde quando o usuário escolher (`Some(caminho)` vai para o campo e
    /// para `on_change`; `None` ou soltar o `Responder` = cancelou).
    ///
    /// ```ignore
    /// .on_browse_async(|_, reply, _| {
    ///     let picked = rfd::AsyncFileDialog::new().pick_file();
    ///     std::thread::spawn(move || {
    ///         reply.send(pollster::block_on(picked).map(|f| f.path().to_owned()));
    ///     });
    /// })
    /// ```
    ///
    /// Crie o diálogo no próprio handler, como acima, e só espere por ele em outra thread: no
    /// macOS os painéis nascem na thread principal (este abre como folha da janela, que continua
    /// desenhando). O `rfd::FileDialog` síncrono trava a janela lá, mesmo chamado de outra thread.
    pub fn on_browse_async(mut self, f: impl Fn(&mut V, Responder<Option<PathBuf>>, &mut EventCx) + 'static) -> Self {
        self.on_browse_async = Some(Rc::new(f));
        self
    }

    /// Clique no botão: o app abre o seletor de arquivo e grava o caminho no estado. Um seletor
    /// síncrono (`rfd::FileDialog`) trava a janela enquanto aberto; ver `on_browse_async`.
    pub fn on_browse(mut self, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        self.on_browse = Some(Rc::new(f));
        self
    }

    /// Caminho editado à mão.
    pub fn on_change(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Arquivos soltos do SO (todos os caminhos), depois de o primeiro ir para o campo.
    pub fn on_drop(mut self, f: impl Fn(&mut V, &[std::path::PathBuf], &mut EventCx) + 'static) -> Self {
        self.on_drop = Some(Rc::new(f));
        self
    }

    /// Id da área que aceita arquivo solto (destaque com `cx.file_drag()`).
    pub fn drop_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "soltar")
    }

    /// Id do botão "Procurar…".
    pub fn browse_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "procurar")
    }
}

impl<V: 'static, L> Component<V> for FileField<'_, V, L>
where
    L: Fn(&mut V) -> &mut TextInputState + Clone + 'static,
{
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let lens = self.lens.clone();
        let mut input = Input::new(self.id, self.state, self.lens).invalid(self.invalid).disabled(self.disabled);
        if let Some(p) = self.placeholder {
            input = input.placeholder(p);
        }
        let change = self.on_change.clone();
        if let Some(f) = self.on_change {
            input = input.on_change(move |v, t, cx| f(v, t, cx));
        }
        let input = div().flex_1().min_w(0.0).child(input.render(cx));
        let (browse, browse_async) = (self.on_browse, self.on_browse_async);
        let set = {
            let (lens, change) = (lens.clone(), change.clone());
            move |v: &mut V, path: &std::path::Path, cx: &mut EventCx| {
                let text = path.to_string_lossy().into_owned();
                lens(v).set_text(text.clone());
                if let Some(f) = &change {
                    f(v, &text, cx);
                }
                cx.notify();
            }
        };
        let set = Rc::new(set);
        let picked = set.clone();
        let icon = if self.folder { "folder" } else { "folder-open" };
        let fg = cx.theme().muted_foreground;
        let button = Button::new(Self::browse_id(self.id), self.button)
            .variant(Variant::Outline)
            .icon(crate::icon::icon(icon).size(14.0).text_color(fg))
            .disabled(self.disabled)
            .on_click(move |v: &mut V, _, cx| {
                if let Some(f) = &browse {
                    f(v, cx);
                }
                if let Some(f) = &browse_async {
                    let set = picked.clone();
                    let reply = cx.responder(move |v: &mut V, path: Option<PathBuf>, cx| {
                        if let Some(p) = path {
                            set(v, &p, cx);
                        }
                    });
                    f(v, reply, cx);
                }
            })
            .render(cx);
        let drop_id = Self::drop_id(self.id);
        let over = !self.disabled && cx.file_drag().is_some_and(|d| d.over == Some(drop_id));
        let theme = cx.theme();
        let (ring, radius) = (theme.ring, theme.radius);
        let (on_drop, folder) = (self.on_drop, self.folder);
        // Borda sempre presente (transparente) para o destaque não deslocar o conteúdo.
        let ring = if over { ring } else { ring.alpha(0.0) };
        let row = div().id(drop_id).w(self.width).gap(8.0).items_center().rounded(radius + 2.0).border(2.0, ring);
        let row = if self.disabled {
            row
        } else {
            row.on_file_drop(move |v: &mut V, ev, cx| {
                let Some(first) = ev.paths.first() else { return };
                set(v, if folder { folder_of(first) } else { first }, cx);
                if let Some(f) = &on_drop {
                    f(v, &ev.paths, cx);
                }
            })
        };
        row.child(input).child(div().flex_shrink_0().child(button))
    }
}

/// A própria pasta, ou a que contém o arquivo.
fn folder_of(path: &std::path::Path) -> &std::path::Path {
    if path.is_dir() { path } else { path.parent().unwrap_or(path) }
}
