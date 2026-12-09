//! Estado puro do `LogView`: linhas `(nível, faixa)` sobre um único `String` (append barato),
//! seleção de linhas, busca (reaproveita `code::find_all`) e a regra de seguir o fim.
use crate::code::find_all;
use crate::text_input::TextInputState;
use std::cell::RefCell;
use std::ops::{Range, RangeInclusive};
use std::rc::Rc;

/// Gravidade de uma linha (decide a cor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LogLevel {
    Trace,
    Debug,
    #[default]
    Info,
    Warn,
    Error,
}

impl LogLevel {
    /// Rótulo curto de largura fixa (`INF`, `WRN`...).
    pub fn tag(self) -> &'static str {
        match self {
            LogLevel::Trace => "TRC",
            LogLevel::Debug => "DBG",
            LogLevel::Info => "INF",
            LogLevel::Warn => "WRN",
            LogLevel::Error => "ERR",
        }
    }
}

/// Segue o fim enquanto a rolagem está no máximo (meio pixel de folga).
pub fn follows_end(offset: f32, max: f32) -> bool {
    offset >= max - 0.5
}

/// Ocorrência: linha e faixa em bytes dentro dela.
pub type LogMatch = (usize, Range<usize>);

/// (versão do texto, busca, maiúsculas) → ocorrências.
type FindCache = (u64, String, bool, Rc<[LogMatch]>);

/// Barra de busca do log (Ctrl+F).
#[derive(Debug, Clone, Default)]
pub struct LogFind {
    pub(crate) open: bool,
    pub query: TextInputState,
    pub case_sensitive: bool,
    pub(crate) current: Option<usize>,
    cache: RefCell<Option<FindCache>>,
}

impl LogFind {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Índice da ocorrência atual em `find_matches`.
    pub fn current(&self) -> Option<usize> {
        self.current
    }
}

#[derive(Debug, Clone, Default)]
pub struct LogState {
    text: String,
    lines: Vec<(LogLevel, Range<usize>)>,
    /// Âncora e ponta da seleção de linhas.
    sel: Option<(usize, usize)>,
    /// Sobe a cada push/clear; invalida o cache da busca.
    version: u64,
    pub find: LogFind,
}

impl LogState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Acrescenta `msg`; cada `\n` vira uma linha nova (um `\n` final e `\r` são ignorados).
    pub fn push(&mut self, level: LogLevel, msg: &str) {
        self.version += 1;
        let msg = msg.strip_suffix('\n').unwrap_or(msg);
        for part in msg.split('\n') {
            let part = part.strip_suffix('\r').unwrap_or(part);
            if !self.lines.is_empty() {
                self.text.push('\n');
            }
            let start = self.text.len();
            self.text.push_str(part);
            self.lines.push((level, start..self.text.len()));
        }
    }

    pub fn clear(&mut self) {
        self.version += 1;
        self.text.clear();
        self.lines.clear();
        self.sel = None;
        self.find.current = None;
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Todo o log, linhas separadas por `\n`.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn line(&self, i: usize) -> Option<(LogLevel, &str)> {
        self.lines.get(i).map(|(l, r)| (*l, &self.text[r.clone()]))
    }

    /// Seleciona a linha `i`; com `extend` (Shift) estende a partir da âncora.
    pub fn select_line(&mut self, i: usize, extend: bool) {
        if self.lines.is_empty() {
            return;
        }
        let i = i.min(self.lines.len() - 1);
        self.sel = match (self.sel, extend) {
            (Some((a, _)), true) => Some((a, i)),
            _ => Some((i, i)),
        };
    }

    pub fn select_all(&mut self) {
        if !self.lines.is_empty() {
            self.sel = Some((0, self.lines.len() - 1));
        }
    }

    pub fn clear_selection(&mut self) {
        self.sel = None;
    }

    /// Linhas selecionadas, em ordem.
    pub fn selection(&self) -> Option<RangeInclusive<usize>> {
        self.sel.map(|(a, b)| a.min(b)..=a.max(b))
    }

    pub fn is_selected(&self, i: usize) -> bool {
        self.selection().is_some_and(|r| r.contains(&i))
    }

    /// Texto das linhas selecionadas, sem nível (vazio sem seleção).
    pub fn selected_text(&self) -> &str {
        match self.selection() {
            Some(r) => &self.text[self.lines[*r.start()].1.start..self.lines[*r.end()].1.end],
            None => "",
        }
    }

    pub fn open_find(&mut self) {
        self.find.open = true;
        self.find.query.select_all();
        self.find.current = None;
    }

    pub fn close_find(&mut self) {
        self.find.open = false;
        self.find.current = None;
    }

    /// Ocorrências da busca (vazio com a barra fechada), em ordem de linha.
    pub fn find_matches(&self) -> Rc<[LogMatch]> {
        let f = &self.find;
        if !f.open || f.query.is_empty() {
            return Rc::from(Vec::new());
        }
        let q = f.query.text();
        let mut cache = f.cache.borrow_mut();
        if let Some((ver, cq, cs, m)) = cache.as_ref()
            && *ver == self.version
            && cq == q
            && *cs == f.case_sensitive
        {
            return m.clone();
        }
        let m: Rc<[LogMatch]> = find_all(&self.text, q, f.case_sensitive, false)
            .into_iter()
            .map(|r| {
                let line = self.lines.partition_point(|(_, l)| l.end < r.start);
                let s = self.lines[line].1.start;
                (line, r.start - s..r.end - s)
            })
            .collect();
        *cache = Some((self.version, q.to_owned(), f.case_sensitive, m.clone()));
        m
    }

    /// Busca mudou: volta para antes da primeira ocorrência.
    pub fn find_changed(&mut self) {
        self.find.current = None;
    }

    /// Anda `delta` ocorrências (em volta), seleciona a linha e a devolve.
    pub fn find_step(&mut self, delta: isize) -> Option<usize> {
        let m = self.find_matches();
        if m.is_empty() {
            self.find.current = None;
            return None;
        }
        let n = m.len() as isize;
        let at = match self.find.current.filter(|c| *c < m.len()) {
            Some(c) => (c as isize + delta).rem_euclid(n) as usize,
            None if delta < 0 => m.len() - 1,
            None => 0,
        };
        self.find.current = Some(at);
        let line = m[at].0;
        self.sel = Some((line, line));
        Some(line)
    }
}
