//! Diff puro: Myers (O((N+M)·D)) sobre fatias, por linhas e por palavras.
//!
//! **Por que implementação própria e não o crate `similar`:** `similar` é ótimo (Myers e
//! Patience, diff intra-linha, deadline), mas o componente só precisa de Myers sobre
//! fatias e de um tokenizador de palavras — ~150 linhas, sem dependência nova, sem
//! adaptar os tipos dele (`DiffOp`, `ChangeTag`) aos nossos e com o limite de custo que
//! a tela quer (`diff_limited`: passou de `D` edições, vira "apaga tudo, insere tudo" no
//! miolo). Se um dia precisarmos de Patience/histograma ou diff de bytes, `similar` volta a
//! ser a escolha natural.
//!
//! Antes do Myers o prefixo e o sufixo comuns são cortados (o caso mais comum: poucas
//! mudanças num arquivo grande sai em tempo linear). O rastro guarda só a janela
//! `-d..=d` de cada passo, então a memória é O(D²), não O(D·(N+M)).
use std::ops::Range;

/// Tipo de uma operação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiffTag {
    Equal,
    Delete,
    Insert,
}

/// Faixa `old` de `a` e `new` de `b`. Em `Delete` `new` é vazia (posição em `b`); em
/// `Insert`, `old` é vazia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffOp {
    pub tag: DiffTag,
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// Limite padrão de edições do Myers (memória ~ D² · 4 bytes: 2000 → 16 MB no pior caso).
pub const MAX_EDITS: usize = 2000;

/// Diff mínimo de `a` para `b`, operações vizinhas do mesmo tipo fundidas.
pub fn diff<T: PartialEq>(a: &[T], b: &[T]) -> Vec<DiffOp> {
    diff_limited(a, b, MAX_EDITS)
}

/// Como `diff`, mas se o miolo (sem prefixo e sufixo comuns) passar de `max_edits`
/// edições, devolve "apaga o miolo, insere o miolo".
pub fn diff_limited<T: PartialEq>(a: &[T], b: &[T], max_edits: usize) -> Vec<DiffOp> {
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut out = Ops::default();
    out.push(DiffTag::Equal, pre);
    match myers(ma, mb, max_edits) {
        Some(script) => script.into_iter().for_each(|t| out.push(t, 1)),
        None => {
            out.push(DiffTag::Delete, ma.len());
            out.push(DiffTag::Insert, mb.len());
        }
    }
    out.push(DiffTag::Equal, suf);
    out.ops
}

/// Junta passos em operações com faixas.
#[derive(Default)]
struct Ops {
    ops: Vec<DiffOp>,
    a: usize,
    b: usize,
}

impl Ops {
    fn push(&mut self, tag: DiffTag, n: usize) {
        if n == 0 {
            return;
        }
        let (da, db) = match tag {
            DiffTag::Equal => (n, n),
            DiffTag::Delete => (n, 0),
            DiffTag::Insert => (0, n),
        };
        match self.ops.last_mut() {
            Some(op) if op.tag == tag => {
                op.old.end += da;
                op.new.end += db;
            }
            _ => self.ops.push(DiffOp { tag, old: self.a..self.a + da, new: self.b..self.b + db }),
        }
        self.a += da;
        self.b += db;
    }
}

/// Roteiro passo a passo (um tag por elemento), ou `None` se passar de `max` edições.
fn myers<T: PartialEq>(a: &[T], b: &[T], max: usize) -> Option<Vec<DiffTag>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    if n == 0 || m == 0 {
        return Some([vec![DiffTag::Delete; a.len()], vec![DiffTag::Insert; b.len()]].concat());
    }
    let total = (n + m) as usize;
    let off = total as isize + 1;
    let mut v = vec![0isize; 2 * total + 3];
    // trace[d]: janela k ∈ -d..=d de `v` antes do passo d.
    let mut trace: Vec<Vec<isize>> = Vec::new();
    'outer: for d in 0..=total as isize {
        if d as usize > max {
            return None;
        }
        trace.push(v[(off - d) as usize..=(off + d) as usize].to_vec());
        for k in (-d..=d).step_by(2) {
            let i = (off + k) as usize;
            let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) { v[i + 1] } else { v[i - 1] + 1 };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x >= n && y >= m {
                break 'outer;
            }
        }
    }
    let mut out = Vec::with_capacity(total);
    let (mut x, mut y) = (n, m);
    for (d, w) in trace.iter().enumerate().rev() {
        let d = d as isize;
        if d == 0 {
            out.extend(std::iter::repeat_n(DiffTag::Equal, x as usize));
            break;
        }
        let g = |k: isize| w[(k + d) as usize];
        let k = x - y;
        let pk = if k == -d || (k != d && g(k - 1) < g(k + 1)) { k + 1 } else { k - 1 };
        let px = g(pk);
        let py = px - pk;
        while x > px && y > py {
            out.push(DiffTag::Equal);
            x -= 1;
            y -= 1;
        }
        if x == px {
            out.push(DiffTag::Insert);
            y -= 1;
        } else {
            out.push(DiffTag::Delete);
            x -= 1;
        }
    }
    out.reverse();
    Some(out)
}

/// Diff de linhas já separadas.
pub fn diff_lines(old: &[&str], new: &[&str]) -> Vec<DiffOp> {
    diff(old, new)
}

/// Fichas de palavra: sequência de letras/dígitos/`_`, sequência de espaços, ou um outro
/// caractere sozinho. Faixas em bytes.
pub fn split_words(s: &str) -> Vec<Range<usize>> {
    #[derive(PartialEq)]
    enum C {
        Word,
        Space,
        Other,
    }
    let class = |c: char| if c.is_alphanumeric() || c == '_' { C::Word } else if c.is_whitespace() { C::Space } else { C::Other };
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut prev: Option<C> = None;
    for (i, c) in s.char_indices() {
        let k = class(c);
        let end = i + c.len_utf8();
        match out.last_mut() {
            Some(r) if k != C::Other && prev.as_ref() == Some(&k) => r.end = end,
            _ => out.push(i..end),
        }
        prev = Some(k);
    }
    out
}

/// Faixas (bytes) que mudaram em cada lado, por palavras; faixas vizinhas fundidas.
pub fn diff_words(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let (wa, wb) = (split_words(old), split_words(new));
    let ta: Vec<&str> = wa.iter().map(|r| &old[r.clone()]).collect();
    let tb: Vec<&str> = wb.iter().map(|r| &new[r.clone()]).collect();
    let (mut ra, mut rb) = (Vec::new(), Vec::new());
    let add = |out: &mut Vec<Range<usize>>, words: &[Range<usize>], r: Range<usize>| {
        if r.is_empty() {
            return;
        }
        let span = words[r.start].start..words[r.end - 1].end;
        match out.last_mut() {
            Some(l) if l.end == span.start => l.end = span.end,
            _ => out.push(span),
        }
    };
    for op in diff(&ta, &tb) {
        match op.tag {
            DiffTag::Equal => {}
            DiffTag::Delete => add(&mut ra, &wa, op.old),
            DiffTag::Insert => add(&mut rb, &wb, op.new),
        }
    }
    (ra, rb)
}
