//! Estado do `ChatPanel`: mensagens, trechos (markdown × código), cache de alturas e
//! a regra de seguir o fim. Tudo puro, testável sem árvore.
use crate::labels::labels;
use crate::components::list::Axis1D;
use crate::rich::RichTextState;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;

/// Quem escreveu a mensagem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
    /// Item desenhado pelo app (`ChatPanel::entry`): chamada de ferramenta, plano, aviso...
    /// Leva a chave dada em `ChatState::push_entry`.
    Entry(u64),
}

/// Pedaço do markdown de uma mensagem: texto corrido ou bloco cercado por ```.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Text(String),
    /// `lang` vem da linha de abertura (pode ser vazio). Bloco sem fechamento (ainda
    /// chegando no streaming) vai até o fim.
    Code { lang: String, code: String },
}

/// Divide o markdown em texto e blocos de código cercados (```), na ordem.
/// Trechos de texto só com espaços somem.
pub fn split_segments(md: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut code: Option<(String, String)> = None;
    let flush = |t: &mut String, out: &mut Vec<Segment>| {
        let s = t.trim_matches('\n');
        if !s.trim().is_empty() {
            out.push(Segment::Text(s.to_owned()));
        }
        t.clear();
    };
    for line in md.split('\n') {
        let fence = line.trim_start().strip_prefix("```");
        match (&mut code, fence) {
            (None, Some(lang)) => {
                flush(&mut text, &mut out);
                code = Some((lang.trim().to_owned(), String::new()));
            }
            (Some(_), Some(rest)) if rest.trim().is_empty() => {
                let (lang, c) = code.take().unwrap_or_default();
                out.push(Segment::Code { lang, code: c });
            }
            (Some((_, c)), _) => {
                if !c.is_empty() {
                    c.push('\n');
                }
                c.push_str(line);
            }
            (None, None) => {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    flush(&mut text, &mut out);
    if let Some((lang, c)) = code {
        out.push(Segment::Code { lang, code: c });
    }
    out
}

/// Trecho já pronto para pintar: markdown vira documento somente leitura.
pub enum ChatPart {
    /// Índice em `ChatMessage::texts`.
    Text(usize),
    Code { lang: String, code: String },
}

/// Uma mensagem com o markdown original e os trechos montados.
pub struct ChatMessage {
    pub role: ChatRole,
    source: String,
    /// O texto aparece como foi escrito, sem ler markdown.
    plain: bool,
    /// Respondendo ainda (streaming).
    pub streaming: bool,
    parts: Vec<ChatPart>,
    /// (markdown do trecho, documento); reaproveitados entre pedaços do streaming.
    texts: Vec<(String, RichTextState)>,
    /// Resumo do conteúdo desenhado pelo app na última construção (`ChatRole::Entry`).
    outline: Cell<Option<u64>>,
}

impl ChatMessage {
    pub fn new(role: ChatRole, md: &str) -> Self {
        Self::build(role, md, false)
    }

    /// Mensagem de texto puro: `*`, `#`, cercas de código e quebras de linha aparecem como estão.
    pub fn plain(role: ChatRole, text: &str) -> Self {
        Self::build(role, text, true)
    }

    fn build(role: ChatRole, text: &str, plain: bool) -> Self {
        let mut m = Self { role, source: String::new(), plain, streaming: false, parts: Vec::new(), texts: Vec::new(), outline: Cell::new(None) };
        m.set_text(text);
        m
    }

    pub fn is_plain(&self) -> bool {
        self.plain
    }

    pub fn text(&self) -> &str {
        &self.source
    }

    pub fn parts(&self) -> &[ChatPart] {
        &self.parts
    }

    pub fn rich(&self, k: usize) -> Option<&RichTextState> {
        self.texts.get(k).map(|t| &t.1)
    }

    /// Troca o texto; só os trechos que mudaram são reconvertidos.
    pub fn set_text(&mut self, md: &str) {
        self.source = md.to_owned();
        self.parts.clear();
        if self.plain {
            self.texts.clear();
            if !md.trim().is_empty() {
                self.texts.push((md.to_owned(), RichTextState::with_text(md).read_only(true)));
                self.parts.push(ChatPart::Text(0));
            }
            return;
        }
        let mut k = 0;
        for seg in split_segments(md) {
            match seg {
                Segment::Code { lang, code } => self.parts.push(ChatPart::Code { lang, code }),
                Segment::Text(s) => {
                    match self.texts.get_mut(k) {
                        Some((old, _)) if *old == s => {}
                        Some(slot) => {
                            slot.1.set_markdown(&s);
                            slot.0 = s;
                        }
                        None => self.texts.push((s.clone(), RichTextState::from_markdown(&s).read_only(true))),
                    }
                    self.parts.push(ChatPart::Text(k));
                    k += 1;
                }
            }
        }
        self.texts.truncate(k);
    }
}

/// Estado do `ChatPanel`: mora na view.
///
/// As alturas medidas ficam em `Cell`/`RefCell` porque são gravadas durante o render
/// (que só vê `&ChatState`), lidas do layout do quadro anterior.
pub struct ChatState {
    messages: Vec<ChatMessage>,
    /// Entrada de texto (TextArea).
    pub input: RichTextState,
    heights: RefCell<Vec<Option<f32>>>,
    /// Largura em que as alturas foram medidas; mudou, mede tudo de novo.
    width: Cell<f32>,
    /// Mensagens medidas cujo conteúdo mudou: valem a altura antiga até medir de novo.
    dirty: RefCell<HashSet<usize>>,
    /// Mudaram desde a última construção: a caixa do último layout ainda é a do conteúdo
    /// velho, então não serve de medida.
    stale: RefCell<HashSet<usize>>,
    busy: bool,
    plain_user: bool,
    pub(crate) following: Cell<bool>,
    pub(crate) last_offset: Cell<f32>,
    /// Documento vazio devolvido por `text_mut` quando o índice sumiu.
    scratch: RichTextState,
}

impl Default for ChatState {
    fn default() -> Self {
        Self {
            messages: Vec::new(),
            input: RichTextState::new().placeholder(labels().chat_placeholder),
            heights: RefCell::new(Vec::new()),
            width: Cell::new(0.0),
            dirty: RefCell::default(),
            stale: RefCell::default(),
            busy: false,
            plain_user: false,
            following: Cell::new(true),
            last_offset: Cell::new(0.0),
            scratch: RichTextState::new().read_only(true),
        }
    }
}

impl ChatState {
    pub fn new() -> Self {
        Self::default()
    }

    /// O que o usuário escreve aparece como foi digitado, sem ler markdown (`ChatRole::User`;
    /// as respostas continuam em markdown). Padrão: markdown nos dois.
    pub fn plain_user(mut self, on: bool) -> Self {
        self.set_plain_user(on);
        self
    }

    /// `plain_user` num estado que já existe: refaz as mensagens do usuário.
    pub fn set_plain_user(&mut self, on: bool) {
        self.plain_user = on;
        for i in 0..self.messages.len() {
            let m = &mut self.messages[i];
            if m.role == ChatRole::User && m.plain != on {
                let text = std::mem::take(&mut m.source);
                *m = ChatMessage::build(m.role, &text, on);
                self.touch(i);
            }
        }
    }

    pub fn messages(&self) -> &[ChatMessage] {
        &self.messages
    }

    pub fn len(&self) -> usize {
        self.messages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// Mensagem pronta (não streaming).
    pub fn push(&mut self, role: ChatRole, md: &str) {
        self.stale.get_mut().insert(self.messages.len());
        self.messages.push(ChatMessage::build(role, md, self.plain_user && role == ChatRole::User));
        self.heights.get_mut().push(None);
    }

    /// Item com conteúdo do app, desenhado por `ChatPanel::entry` com esta `key` (índice ou
    /// id que o app escolhe). Encerra o texto que estava chegando: o próximo `append` abre
    /// outra resposta depois do item.
    pub fn push_entry(&mut self, key: u64) {
        if let Some(m) = self.messages.last_mut() {
            m.streaming = false;
        }
        self.push(ChatRole::Entry(key), "");
    }

    /// Mede de novo os itens com esta `key`. Mudança de texto ou de estrutura (abrir uma
    /// dobra) é percebida sozinha; chame quando só o estilo mudar a altura.
    pub fn entry_changed(&mut self, key: u64) {
        for i in 0..self.messages.len() {
            if self.messages[i].role == ChatRole::Entry(key) {
                self.touch(i);
            }
        }
    }

    /// Troca o markdown da mensagem `i` (o app guarda a conversa e sincroniza). Igual ao
    /// atual, não faz nada.
    pub fn set_text(&mut self, i: usize, md: &str) {
        if let Some(m) = self.messages.get_mut(i).filter(|m| m.source != md) {
            m.set_text(md);
            self.touch(i);
        }
    }

    /// Fica só com as `n` primeiras mensagens.
    pub fn truncate(&mut self, n: usize) {
        self.messages.truncate(n);
        self.heights.get_mut().truncate(n);
        self.dirty.get_mut().retain(|&i| i < n);
        self.stale.get_mut().retain(|&i| i < n);
    }

    fn touch(&mut self, i: usize) {
        self.dirty.get_mut().insert(i);
        self.stale.get_mut().insert(i);
    }

    fn touch_last(&mut self) {
        if let Some(i) = self.messages.len().checked_sub(1) {
            self.touch(i);
        }
    }

    /// O agente trabalha mesmo sem texto chegando (rodando uma ferramenta): mostra os pontos
    /// e troca Enviar por Parar.
    pub fn set_busy(&mut self, on: bool) {
        self.busy = on;
    }

    /// Recebendo texto ou ocupado (`set_busy`).
    pub fn is_busy(&self) -> bool {
        self.busy || self.is_streaming()
    }

    /// Abre uma resposta do assistente vazia, que recebe `append`.
    pub fn start_stream(&mut self) {
        self.push(ChatRole::Assistant, "");
        if let Some(m) = self.messages.last_mut() {
            m.streaming = true;
        }
    }

    /// Acrescenta um pedaço à última mensagem (só ela é re-medida). Depois de um item do app,
    /// abre uma resposta nova.
    pub fn append(&mut self, delta: &str) {
        if self.messages.last().is_some_and(|m| matches!(m.role, ChatRole::Entry(_))) {
            self.start_stream();
        }
        let Some(m) = self.messages.last_mut() else { return };
        let mut s = std::mem::take(&mut m.source);
        s.push_str(delta);
        m.set_text(&s);
        self.touch_last();
    }

    /// Fim do streaming.
    pub fn finish_stream(&mut self) {
        if let Some(m) = self.messages.last_mut() {
            m.streaming = false;
        }
        self.touch_last();
    }

    pub fn is_streaming(&self) -> bool {
        self.messages.last().is_some_and(|m| m.streaming)
    }

    pub fn clear(&mut self) {
        self.truncate(0);
        self.busy = false;
        self.following.set(true);
    }

    /// Texto da entrada, aparado; esvazia a entrada. `None` se só havia espaços.
    pub fn take_input(&mut self) -> Option<String> {
        let t = self.input.text().trim().to_owned();
        if t.is_empty() {
            return None;
        }
        self.input.set_text("");
        Some(t)
    }

    /// Documento do trecho `k` da mensagem `i` (lente dos trechos somente leitura).
    pub fn text_mut(&mut self, i: usize, k: usize) -> &mut RichTextState {
        match self.messages.get_mut(i).and_then(|m| m.texts.get_mut(k)) {
            Some(t) => &mut t.1,
            None => &mut self.scratch,
        }
    }

    /// Altura usada para a mensagem `i`: a medida ou `estimate`.
    pub fn height(&self, i: usize, estimate: f32) -> f32 {
        self.heights.borrow().get(i).copied().flatten().unwrap_or(estimate)
    }

    /// Eixo com as alturas atuais (medidas ou estimadas).
    pub fn axis(&self, estimate: f32, gap: f32) -> Axis1D {
        let sizes: Vec<f32> = self.heights.borrow().iter().map(|h| h.unwrap_or(estimate)).collect();
        Axis1D::from_sizes(&sizes, gap)
    }

    /// Avisa a largura do layout; se mudou, esquece todas as alturas.
    pub fn set_width(&self, w: f32) {
        if (self.width.get() - w).abs() > 0.5 {
            self.width.set(w);
            self.heights.borrow_mut().iter_mut().for_each(|h| *h = None);
        }
    }

    /// Precisa medir `i`? Sem altura ainda, ou o conteúdo mudou.
    pub fn needs_measure(&self, i: usize) -> bool {
        let unknown = self.heights.borrow().get(i).is_some_and(Option::is_none);
        unknown || self.dirty.borrow().contains(&i)
    }

    /// A caixa de `i` no último layout serve de medida? Só se `i` falta medir (ou é do app, que
    /// muda sem avisar) e foi construída depois da última mudança.
    pub(crate) fn can_measure(&self, i: usize) -> bool {
        let entry = self.messages.get(i).is_some_and(|m| matches!(m.role, ChatRole::Entry(_)));
        (entry || self.needs_measure(i)) && !self.stale.borrow().contains(&i)
    }

    /// `i` acabou de ser construída com o conteúdo atual: o próximo layout a mede. `outline`
    /// resume o conteúdo de um item do app; se mudou, falta medir.
    pub(crate) fn built(&self, i: usize, outline: Option<u64>) {
        self.stale.borrow_mut().remove(&i);
        if let Some(m) = self.messages.get(i)
            && outline.is_some()
            && m.outline.replace(outline) != outline
        {
            self.dirty.borrow_mut().insert(i);
        }
    }

    /// Grava a altura medida de `i`. Devolve `true` se mudou (o layout precisa refazer).
    pub fn record_height(&self, i: usize, h: f32) -> bool {
        self.dirty.borrow_mut().remove(&i);
        let mut hs = self.heights.borrow_mut();
        let Some(slot) = hs.get_mut(i) else { return false };
        let changed = slot.is_none_or(|old| (old - h).abs() > 0.5);
        *slot = Some(h);
        changed
    }
}

/// Continua seguindo o fim? Sim se está no fim, ou se seguia e o usuário não rolou para
/// cima (o conteúdo cresceu embaixo, mas o deslocamento não diminuiu).
pub fn keep_following(was: bool, prev_offset: f32, offset: f32, max: f32) -> bool {
    offset >= max - 0.5 || (was && offset >= prev_offset - 0.5)
}

/// Opacidade do ponto `k` (0..3) do indicador "digitando", com `p` = fase 0..1 do loop.
/// Cada ponto acende um terço de ciclo depois do anterior.
pub fn dot_alpha(p: f32, k: usize) -> f32 {
    let x = (p - k as f32 / 3.0).rem_euclid(1.0);
    let wave = 1.0 - (x * 2.0 - 1.0).abs(); // 0 → 1 → 0
    0.3 + 0.7 * wave
}
