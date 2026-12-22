//! Mapa de teclas da janela: atalhos globais (`App::bind`, `cx.bind`) despachados pelo teclado.
use super::keystroke::Keystroke;
use crate::cx::EventCx;
use std::any::Any;
use std::rc::Rc;

/// Ação de um atalho.
pub type Command<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;

/// Pedido de mudança no mapa vindo de um handler (`cx.bind`/`cx.unbind`). O comando vai com o
/// tipo apagado (`Command<V>` dentro de `Box<dyn Any>`) porque `EventCx` não é genérico.
pub(crate) enum KeymapOp {
    Bind(Keystroke, BindScope, Box<dyn Any>),
    Unbind(Keystroke),
}

/// Onde um atalho da janela vale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BindScope {
    /// Sempre, inclusive com um diálogo aberto.
    #[default]
    Always,
    /// Só sem overlay modal aberto (`Dialog`, `overlay(..).modal()`): com ele, a tecla segue para o
    /// diálogo como se o atalho não existisse. Popover, menu e `Command` não são modais.
    OutsideModals,
}

/// Atalhos em ordem de registro; o último registrado para a mesma combinação vence. Um `Vec`
/// pequeno com busca linear: vazio, o despacho não custa nada além de `is_empty`.
pub struct Keymap<V> {
    bindings: Vec<(Keystroke, BindScope, Command<V>)>,
}

impl<V> Default for Keymap<V> {
    fn default() -> Self {
        Self { bindings: Vec::new() }
    }
}

impl<V> Keymap<V> {
    /// Liga `ks` a `cmd`, trocando o comando anterior da mesma combinação.
    pub fn bind(&mut self, ks: Keystroke, cmd: Command<V>) {
        self.bind_in(BindScope::Always, ks, cmd);
    }

    /// `bind` com o alcance do atalho.
    pub fn bind_in(&mut self, scope: BindScope, ks: Keystroke, cmd: Command<V>) {
        self.unbind(ks);
        self.bindings.push((ks, scope, cmd));
    }

    /// Remove o atalho de `ks`. Devolve `true` se existia.
    pub fn unbind(&mut self, ks: Keystroke) -> bool {
        let n = self.bindings.len();
        self.bindings.retain(|(k, ..)| *k != ks);
        self.bindings.len() != n
    }

    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    /// Comando ligado à combinação normalizada `ks` que vale agora (`modal` = há um modal aberto).
    pub(crate) fn find(&self, ks: &Keystroke, modal: bool) -> Option<Command<V>> {
        self.bindings.iter().find(|(k, s, _)| k == ks && !(modal && *s == BindScope::OutsideModals)).map(|(.., c)| c.clone())
    }
}

impl<V: 'static> Keymap<V> {
    /// Aplica os pedidos feitos por handlers. Comando de outro tipo de view é ignorado.
    pub(crate) fn apply(&mut self, ops: Vec<KeymapOp>) {
        for op in ops {
            match op {
                KeymapOp::Bind(ks, scope, cmd) => {
                    if let Ok(c) = cmd.downcast::<Command<V>>() {
                        self.bind_in(scope, ks, *c);
                    }
                }
                KeymapOp::Unbind(ks) => {
                    self.unbind(ks);
                }
            }
        }
    }
}

/// Parse para `bind` com atalho literal: texto inválido é erro de programação.
pub(crate) fn parse_or_panic(s: &str) -> Keystroke {
    Keystroke::parse(s).unwrap_or_else(|e| panic!("atalho inválido {s:?}: {e}"))
}
