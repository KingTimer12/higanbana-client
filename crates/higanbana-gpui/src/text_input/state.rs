//! Estado de um campo de texto de uma linha: buffer UTF-8, cursor e seleção.
use std::borrow::Cow;
use std::ops::Range;
use std::time::Instant;
use zeroize::{Zeroize, Zeroizing};

/// Capacidade reservada de um buffer secreto: digitar uma senha comum não realoca
/// (cada realocação deixaria uma cópia do texto no heap antigo).
pub const SECRET_CAPACITY: usize = 256;

/// Estado editável guardado na view. Índices são bytes UTF-8 e sempre caem
/// em fronteira de caractere (nunca partem um codepoint).
///
/// Não há desfazer/refazer aqui (de propósito: nada de histórico com cópias da senha);
/// um teste garante que continue assim.
#[derive(Clone)]
pub struct TextInputState {
    /// Zerado ao soltar (sempre); no modo secreto também ao crescer e em `clear`.
    pub(crate) text: Zeroizing<String>,
    /// Posição do cursor (ponta móvel da seleção).
    pub(crate) caret: usize,
    /// Ponta fixa da seleção; == caret quando não há seleção.
    pub(crate) anchor: usize,
    pub(crate) placeholder: Cow<'static, str>,
    /// Última edição/movimento: o cursor fica aceso logo depois (piscar recomeça).
    pub(crate) epoch: Instant,
    /// Modo senha: capacidade fixa reservada e cópias antigas zeradas à mão.
    pub(crate) secret: bool,
}

impl std::fmt::Debug for TextInputState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text: &dyn std::fmt::Debug = if self.secret { &"<secreto>" } else { &*self.text };
        f.debug_struct("TextInputState").field("text", text).field("caret", &self.caret).field("anchor", &self.anchor).field("secret", &self.secret).finish()
    }
}

impl Default for TextInputState {
    fn default() -> Self {
        Self::new()
    }
}

impl TextInputState {
    pub fn new() -> Self {
        Self { text: Zeroizing::new(String::new()), caret: 0, anchor: 0, placeholder: Cow::Borrowed(""), epoch: Instant::now(), secret: false }
    }

    /// Estado com texto inicial e cursor no fim.
    pub fn with_text(text: impl Into<String>) -> Self {
        let mut s = Self::new();
        s.set_text(text);
        s
    }

    /// Estado em modo secreto (senha), vazio e com [`SECRET_CAPACITY`] reservada.
    pub fn secret() -> Self {
        let mut s = Self::new();
        s.set_secret(true);
        s
    }

    /// Liga/desliga o modo secreto. Ligar reserva a capacidade fixa (movendo o texto
    /// para um buffer novo e zerando o antigo).
    pub fn set_secret(&mut self, on: bool) {
        self.secret = on;
        if on {
            self.reserve_secret(0);
        }
    }

    pub fn is_secret(&self) -> bool {
        self.secret
    }

    /// Garante espaço para mais `extra` bytes sem o `String` realocar sozinho: aloca o
    /// novo, copia e zera o antigo. Fora do modo secreto não faz nada.
    pub(crate) fn reserve_secret(&mut self, extra: usize) {
        let need = self.text.len() + extra;
        if !self.secret || (need <= self.text.capacity() && self.text.capacity() >= SECRET_CAPACITY) {
            return;
        }
        let cap = need.max(SECRET_CAPACITY).max(self.text.capacity() * 2);
        let mut fresh = String::with_capacity(cap);
        fresh.push_str(&self.text);
        self.text.zeroize();
        self.text = Zeroizing::new(fresh);
    }

    /// Apaga o texto zerando o buffer (a capacidade fica).
    pub fn clear(&mut self) {
        self.text.zeroize();
        self.caret = 0;
        self.anchor = 0;
        self.touch();
    }

    /// Texto mostrado em cinza enquanto o campo está vazio.
    pub fn placeholder(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = text.into();
        self
    }

    pub fn set_placeholder(&mut self, text: impl Into<Cow<'static, str>>) {
        self.placeholder = text.into();
    }

    pub fn placeholder_text(&self) -> &str {
        &self.placeholder
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Troca o texto todo (quebras de linha viram espaço) e põe o cursor no fim.
    pub fn set_text(&mut self, text: impl Into<String>) {
        let mut t: String = text.into();
        if t.contains(['\n', '\r']) {
            t = t.replace("\r\n", " ").replace(['\n', '\r'], " ");
        }
        if self.secret {
            self.text.zeroize();
            self.reserve_secret(t.len());
            self.text.push_str(&t);
            t.zeroize();
        } else {
            self.text = Zeroizing::new(t);
        }
        self.caret = self.text.len();
        self.anchor = self.caret;
        self.touch();
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    /// Seleção ordenada (vazia se não há seleção).
    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    pub fn selected_text(&self) -> &str {
        &self.text[self.selection()]
    }

    /// Instante da última mudança (base do piscar do cursor).
    pub fn epoch(&self) -> Instant {
        self.epoch
    }

    /// Põe o cursor em `index` (ajustado para a fronteira de caractere anterior).
    /// `extend` mantém a âncora (Shift+clique, arraste).
    pub fn set_caret(&mut self, index: usize, extend: bool) {
        let mut i = index.min(self.text.len());
        while !self.text.is_char_boundary(i) {
            i -= 1;
        }
        self.caret = i;
        if !extend {
            self.anchor = i;
        }
        self.touch();
    }

    /// Seleciona tudo (Ctrl+A).
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
        self.touch();
    }

    pub(crate) fn touch(&mut self) {
        self.epoch = Instant::now();
    }
}
