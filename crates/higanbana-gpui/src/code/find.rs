//! Buscar e substituir: ocorrências (com/sem maiúsculas, palavra inteira), a atual
//! e os campos da barra de busca.
use super::state::CodeEditorState;
use crate::text_input::TextInputState;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// Todas as ocorrências de `query` em `text`, sem sobreposição.
pub fn find_all(text: &str, query: &str, case_sensitive: bool, whole_word: bool) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let bounded = |r: &Range<usize>| !whole_word || (!word(text[..r.start].chars().next_back()) && !word(text[r.end..].chars().next()));
    let mut out = Vec::new();
    if case_sensitive {
        out.extend(text.match_indices(query).map(|(i, q)| i..i + q.len()).filter(bounded));
        return out;
    }
    if query.is_ascii() {
        // Comparação por bytes sem alocar; só começa em fronteira de caractere.
        let (t, q) = (text.as_bytes(), query.as_bytes());
        let mut i = 0;
        while i + q.len() <= t.len() {
            if text.is_char_boundary(i) && t[i..i + q.len()].eq_ignore_ascii_case(q) {
                let r = i..i + q.len();
                if bounded(&r) {
                    out.push(r);
                    i += q.len();
                    continue;
                }
            }
            i += 1;
        }
        return out;
    }
    let lower = |c: char| c.to_lowercase();
    let mut i = 0;
    while i < text.len() {
        let mut it = text[i..].char_indices();
        let mut end = None;
        let mut q = query.chars();
        loop {
            match (q.next(), it.next()) {
                (None, Some((k, _))) => {
                    end = Some(i + k);
                    break;
                }
                (None, None) => {
                    end = Some(text.len());
                    break;
                }
                (Some(a), Some((_, b))) if lower(a).eq(lower(b)) => {}
                _ => break,
            }
        }
        match end.map(|e| i..e).filter(bounded) {
            Some(r) => {
                i = r.end;
                out.push(r);
            }
            None => i += text[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
    out
}

/// Barra de busca: campos, opções e a ocorrência escolhida.
#[derive(Debug, Clone, Default)]
pub struct FindState {
    pub(crate) open: bool,
    pub(crate) replacing: bool,
    pub query: TextInputState,
    pub replacement: TextInputState,
    pub case_sensitive: bool,
    pub whole_word: bool,
    /// Índice da ocorrência atual em `matches`.
    pub(crate) current: Option<usize>,
    /// (versão do texto, busca, opções) → ocorrências; refeito só quando algo muda.
    cache: RefCell<Option<FindCache>>,
}

/// Versão do texto, busca, maiúsculas, palavra inteira e as ocorrências achadas.
type FindCache = (u64, String, bool, bool, Rc<[Range<usize>]>);

impl FindState {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_replacing(&self) -> bool {
        self.replacing
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }
}

impl CodeEditorState {
    pub fn find(&self) -> &FindState {
        &self.find
    }

    pub fn find_mut(&mut self) -> &mut FindState {
        &mut self.find
    }

    /// Ocorrências da busca atual (vazio com a barra fechada).
    pub fn find_matches(&self) -> Rc<[Range<usize>]> {
        let f = &self.find;
        if !f.open || f.query.is_empty() {
            return Rc::from(Vec::new());
        }
        let q = f.query.text();
        let mut cache = f.cache.borrow_mut();
        if let Some((v, cq, cs, ww, m)) = cache.as_ref()
            && *v == self.version
            && cq == q
            && *cs == f.case_sensitive
            && *ww == f.whole_word
        {
            return m.clone();
        }
        let m: Rc<[Range<usize>]> = find_all(&self.text, q, f.case_sensitive, f.whole_word).into();
        *cache = Some((self.version, q.to_owned(), f.case_sensitive, f.whole_word, m.clone()));
        m
    }

    /// Abre a barra (com o texto selecionado, se for de uma linha) e escolhe a
    /// primeira ocorrência depois do cursor.
    pub fn open_find(&mut self, replacing: bool) {
        let sel = self.selected_text();
        if !sel.is_empty() && !sel.contains('\n') {
            let s = sel.to_owned();
            self.find.query.set_text(s);
        }
        self.find.query.select_all();
        self.find.open = true;
        self.find.replacing |= replacing;
        self.find.current = None;
        self.find_step(0);
    }

    pub fn close_find(&mut self) {
        self.find.open = false;
        self.find.current = None;
    }

    pub fn set_replacing(&mut self, on: bool) {
        self.find.replacing = on;
    }

    /// Escolhe a ocorrência `delta` passos adiante (0 = a primeira a partir do cursor)
    /// e a seleciona.
    pub fn find_step(&mut self, delta: isize) -> bool {
        let m = self.find_matches();
        if m.is_empty() {
            self.find.current = None;
            return false;
        }
        let n = m.len() as isize;
        let at = match self.find.current.filter(|c| *c < m.len()) {
            Some(c) if delta != 0 => (c as isize + delta).rem_euclid(n) as usize,
            _ => {
                let from = self.selection().start;
                let first = m.iter().position(|r| r.start >= from).unwrap_or(0);
                if delta < 0 { (first as isize - 1).rem_euclid(n) as usize } else { first }
            }
        };
        self.find.current = Some(at);
        self.set_selection(m[at].clone());
        true
    }

    /// Busca mudou (texto/opções): volta à primeira ocorrência depois do cursor.
    pub fn find_changed(&mut self) {
        self.find.current = None;
        let start = self.selection().start;
        self.set_caret(start, false);
        self.find_step(0);
    }

    /// Substitui a ocorrência atual e vai para a próxima.
    pub fn replace_current(&mut self) -> bool {
        let m = self.find_matches();
        let Some(r) = self.find.current.and_then(|c| m.get(c)).cloned() else {
            return self.find_step(0);
        };
        let with = self.find.replacement.text().to_owned();
        self.replace_range(r.clone(), &with);
        self.set_caret(r.start + with.len(), false);
        self.find.current = None;
        self.find_step(0);
        true
    }

    /// Substitui todas numa troca só (um passo de desfazer). Devolve quantas.
    pub fn replace_all(&mut self) -> usize {
        let m = self.find_matches();
        if m.is_empty() || self.read_only {
            return 0;
        }
        let with = self.find.replacement.text();
        let (first, last) = (m[0].start, m[m.len() - 1].end);
        let mut out = String::with_capacity(last - first);
        let mut at = first;
        for r in m.iter() {
            out.push_str(&self.text[at..r.start]);
            out.push_str(with);
            at = r.end;
        }
        self.replace_range(first..last, &out);
        self.find.current = None;
        m.len()
    }
}
