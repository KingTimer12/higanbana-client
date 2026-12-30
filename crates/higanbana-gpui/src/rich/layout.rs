//! Layout de texto com quebra de linha para a text area e o editor rico: cada
//! parágrafo vira linhas visuais (x de cada fronteira de caractere e pedaços com
//! estilo). O layout de um parágrafo fica em cache pelo conteúdo e pela largura, então
//! editar um parágrafo não remede os outros.
use super::doc::{Align, Attrs, Block, BlockKind, Doc};
use crate::hash::{key_hasher, KeyHasher};
use crate::layout::{MeasureCache, TextMeasurer};
use crate::style::TextStyle;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

/// Recuo por nível de lista/recuo.
pub(crate) const INDENT_W: f32 = 24.0;
/// Margem interna dos blocos de código.
pub(crate) const CODE_PAD: f32 = 10.0;
/// Espaço do traço da citação.
pub(crate) const QUOTE_W: f32 = 16.0;

/// Como o texto é montado (vem do elemento).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FlowSettings {
    /// Editor rico (blocos e estilos valem) ou text area (tudo no estilo base).
    pub rich: bool,
    /// Altura da linha em múltiplos da altura do texto.
    pub line_height: f32,
    /// Espaço entre parágrafos (só no modo rico).
    pub para_gap: f32,
    /// Família do código (em linha e em bloco).
    pub mono: Rc<str>,
}

impl Default for FlowSettings {
    fn default() -> Self {
        Self { rich: false, line_height: 1.4, para_gap: 6.0, mono: crate::element::CODE_FONT.into() }
    }
}

/// Pedaço de uma linha num estilo só.
#[derive(Debug, Clone)]
pub(crate) struct Piece {
    /// Bytes relativos ao parágrafo.
    pub range: Range<usize>,
    /// x relativo ao começo da linha.
    pub x: f32,
    pub w: f32,
    pub style: TextStyle,
    pub text_h: f32,
    pub attrs: Rc<Attrs>,
}

/// Linha visual de um parágrafo.
#[derive(Debug, Clone)]
pub(crate) struct VLine {
    /// Bytes relativos ao parágrafo (sem o `\n`).
    pub range: Range<usize>,
    /// Topo relativo ao parágrafo.
    pub y: f32,
    pub h: f32,
    /// Deslocamento do alinhamento.
    pub dx: f32,
    /// x de cada fronteira de caractere da linha (o primeiro é 0).
    pub xs: Vec<f32>,
    pub pieces: Vec<Piece>,
}

impl VLine {
    pub fn width(&self) -> f32 {
        self.xs.last().copied().unwrap_or(0.0)
    }
}

#[derive(Debug)]
pub(crate) struct ParaLayout {
    pub lines: Vec<VLine>,
    pub height: f32,
    /// Altura do texto no estilo do bloco (marcadores, caixa de tarefa).
    pub text_h: f32,
}

/// Parágrafo posicionado.
#[derive(Debug, Clone)]
pub(crate) struct Placed {
    /// Byte absoluto do começo.
    pub start: usize,
    /// Topo do texto (depois da margem de cima).
    pub y: f32,
    /// Começo do texto (recuo, marcador, citação).
    pub x: f32,
    /// Topo e altura da caixa inteira (com margens internas do bloco de código).
    pub box_y: f32,
    pub box_h: f32,
    pub block: Block,
    pub marker: Option<Rc<str>>,
    pub layout: Rc<ParaLayout>,
}

/// Layout do documento inteiro (coordenadas relativas ao canto do texto).
#[derive(Debug)]
pub struct FlowLayout {
    pub(crate) paras: Vec<Placed>,
    pub(crate) height: f32,
    pub(crate) width: f32,
    pub(crate) version: u64,
}

/// Estilo do texto de um bloco (títulos maiores, código monoespaçado).
pub(crate) fn block_style(base: &TextStyle, kind: BlockKind, s: &FlowSettings) -> TextStyle {
    let mut t = base.clone();
    if !s.rich {
        return t;
    }
    match kind {
        BlockKind::Heading(level) => {
            t.size = (base.size * [1.8, 1.45, 1.2][(level.clamp(1, 3) - 1) as usize]).round();
            t.font.weight = t.font.weight.max(if level == 3 { 600 } else { 700 });
        }
        BlockKind::CodeBlock => {
            t.font.family = s.mono.clone();
            t.size = (base.size * 0.92).round();
        }
        _ => {}
    }
    t
}

/// Estilo de um trecho dentro do bloco.
pub(crate) fn run_style(block: &TextStyle, base: &TextStyle, a: &Attrs, s: &FlowSettings) -> TextStyle {
    if !s.rich {
        return block.clone();
    }
    let mut t = block.clone();
    if a.bold {
        t.font.weight = t.font.weight.max(700);
    }
    if a.italic {
        t.font.italic = true;
    }
    if a.code && t.font.family != s.mono {
        t.font.family = s.mono.clone();
        t.size = (block.size.min(base.size * 1.2) * 0.92).round();
    }
    t
}

fn hash_attrs(a: &Attrs, h: &mut KeyHasher) {
    (a.bold, a.italic, a.underline, a.strike, a.code).hash(h);
    // Cores não mudam medidas; o link só pinta. Ficam fora da chave.
}

/// Chave do cache de um parágrafo.
fn para_key(doc: &Doc, p: usize, block: Block, width: f32, base: &TextStyle, s: &FlowSettings) -> u64 {
    let mut h = key_hasher();
    0xF10Fu16.hash(&mut h);
    let r = doc.para_range(p);
    doc.text[r.clone()].hash(&mut h);
    if s.rich {
        block.hash(&mut h);
        for (x, a) in doc.runs_in(r.clone()) {
            (x.start - r.start, x.end - r.start).hash(&mut h);
            hash_attrs(a, &mut h);
        }
    }
    width.to_bits().hash(&mut h);
    base.font.hash(&mut h);
    base.size.to_bits().hash(&mut h);
    s.rich.hash(&mut h);
    s.line_height.to_bits().hash(&mut h);
    s.mono.hash(&mut h);
    h.finish()
}

/// Quebra (greedy) as fronteiras `xs` de `chars` na largura `w`: devolve os índices de
/// caractere onde cada linha começa. Quebra depois de espaço; palavra maior que a
/// linha é cortada; caracteres largos (CJK) quebram em qualquer ponto.
pub(crate) fn wrap(chars: &[char], xs: &[f32], w: f32) -> Vec<usize> {
    let mut starts = vec![0usize];
    let mut ls = 0usize;
    let mut brk: Option<usize> = None;
    for (ci, &ch) in chars.iter().enumerate() {
        if ch.is_whitespace() {
            brk = Some(ci + 1);
            continue;
        }
        if crate::code::lines::char_cols(ch) == 2 && ci > ls {
            brk = Some(ci);
        }
        if xs[ci + 1] - xs[ls] > w && ci > ls {
            let at = brk.filter(|&b| b > ls && b <= ci).unwrap_or(ci);
            starts.push(at);
            ls = at;
            brk = None;
            // A palavra que sobrou pode ainda não caber: o laço continua dela.
            if crate::code::lines::char_cols(ch) == 2 && ci > ls {
                brk = Some(ci);
            }
        }
    }
    starts
}

/// Layout de um parágrafo (cacheado).
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_para(cache: &mut MeasureCache, m: &mut dyn TextMeasurer, doc: &Doc, p: usize, block: Block, width: f32, base: &TextStyle, s: &FlowSettings) -> Rc<ParaLayout> {
    let key = para_key(doc, p, block, width, base, s);
    if let Some(l) = cache.flow.get(&key) {
        return l.clone();
    }
    let r = doc.para_range(p);
    let text = &doc.text[r.clone()];
    let bstyle = block_style(base, block.kind, s);
    let text_h = cache.measure(m, " ", &bstyle, None).height;
    let lh = (text_h * s.line_height).round().max(text_h);

    // Caracteres, bytes, x de cada fronteira e o estilo de cada trecho.
    let mut chars: Vec<char> = Vec::with_capacity(text.len());
    let mut bytes: Vec<usize> = Vec::with_capacity(text.len() + 1);
    let mut xs: Vec<f32> = vec![0.0];
    let mut runs: Vec<(Range<usize>, TextStyle, f32, Rc<Attrs>)> = Vec::new();
    let mut tmp = Vec::new();
    let plain_runs;
    let src: Box<dyn Iterator<Item = (Range<usize>, Rc<Attrs>)>> = if s.rich {
        Box::new(doc.runs_in(r.clone()).map(|(x, a)| (x.start - r.start..x.end - r.start, a.clone())))
    } else {
        plain_runs = (!text.is_empty()).then(|| (0..text.len(), Rc::new(Attrs::default())));
        Box::new(plain_runs.into_iter())
    };
    for (x, a) in src {
        let st = run_style(&bstyle, base, &a, s);
        let seg = &text[x.clone()];
        m.caret_positions(seg, &st, &mut tmp);
        let x0 = *xs.last().expect("xs");
        for (k, (b, c)) in seg.char_indices().enumerate() {
            chars.push(c);
            bytes.push(x.start + b);
            xs.push(x0 + tmp.get(k + 1).copied().unwrap_or_else(|| tmp.last().copied().unwrap_or(0.0)));
        }
        let h = if st.font.family == bstyle.font.family && st.size == bstyle.size { text_h } else { cache.measure(m, " ", &st, None).height };
        runs.push((x, st, h, a));
    }
    bytes.push(text.len());

    let starts = if width > 0.0 { wrap(&chars, &xs, width) } else { vec![0] };
    let mut lines = Vec::with_capacity(starts.len());
    for (li, &cs) in starts.iter().enumerate() {
        let ce = starts.get(li + 1).copied().unwrap_or(chars.len());
        let (bs, be) = (bytes[cs], bytes[ce]);
        let x0 = xs[cs];
        let line_xs: Vec<f32> = xs[cs..=ce].iter().map(|x| x - x0).collect();
        // Largura sem o espaço do fim (alinhamento).
        let mut te = ce;
        while te > cs && chars[te - 1].is_whitespace() {
            te -= 1;
        }
        let used = xs[te] - x0;
        let dx = match block.align {
            _ if !s.rich => 0.0,
            Align::Left => 0.0,
            Align::Center => ((width - used) / 2.0).max(0.0),
            Align::Right => (width - used).max(0.0),
        };
        let mut pieces = Vec::new();
        for (x, st, h, a) in &runs {
            let (a0, b0) = (x.start.max(bs), x.end.min(be));
            if a0 >= b0 {
                continue;
            }
            let c0 = bytes.partition_point(|&b| b < a0);
            let c1 = bytes.partition_point(|&b| b < b0);
            pieces.push(Piece { range: a0..b0, x: xs[c0] - x0, w: xs[c1] - xs[c0], style: st.clone(), text_h: *h, attrs: a.clone() });
        }
        lines.push(VLine { range: bs..be, y: li as f32 * lh, h: lh, dx, xs: line_xs, pieces });
    }
    let l = Rc::new(ParaLayout { height: lines.len() as f32 * lh, lines, text_h });
    cache.put_flow(key, l.clone());
    l
}

/// Marcadores de lista por nível.
const BULLETS: [&str; 3] = ["•", "◦", "▪"];

/// Monta o documento inteiro na largura `width`.
pub(crate) fn layout_flow(cache: &mut MeasureCache, m: &mut dyn TextMeasurer, doc: &Doc, width: f32, base: &TextStyle, s: &FlowSettings) -> FlowLayout {
    let mut paras = Vec::with_capacity(doc.para_count());
    let mut y = 0.0f32;
    let mut counters = [0u32; 8];
    let n = doc.para_count();
    for p in 0..n {
        let block = if s.rich { doc.blocks[p] } else { Block::default() };
        let indent = block.indent as f32 * INDENT_W;
        let (x, right) = match block.kind {
            _ if !s.rich => (0.0, 0.0),
            k if k.is_list() => (indent + INDENT_W, 0.0),
            BlockKind::Quote => (indent + QUOTE_W, 0.0),
            BlockKind::CodeBlock => (indent + CODE_PAD, CODE_PAD),
            _ => (indent, 0.0),
        };
        let avail = (width - x - right).max(8.0);
        let layout = layout_para(cache, m, doc, p, block, avail, base, s);
        let d = block.indent as usize % counters.len();
        let marker: Option<Rc<str>> = match block.kind {
            BlockKind::Numbered if s.rich => {
                counters[d] += 1;
                counters[d + 1..].iter_mut().for_each(|c| *c = 0);
                Some(format!("{}.", counters[d]).into())
            }
            BlockKind::Bullet if s.rich => {
                counters[d..].iter_mut().for_each(|c| *c = 0);
                Some(BULLETS[d % BULLETS.len()].into())
            }
            k if k.is_list() && s.rich => {
                counters[d..].iter_mut().for_each(|c| *c = 0);
                None
            }
            _ => {
                counters = [0; 8];
                None
            }
        };
        let prev = (p > 0 && s.rich).then(|| doc.blocks[p - 1].kind);
        let next = (p + 1 < n && s.rich).then(|| doc.blocks[p + 1].kind);
        let code = s.rich && block.kind == BlockKind::CodeBlock;
        let pad_top = if code && prev != Some(BlockKind::CodeBlock) { CODE_PAD * 0.8 } else { 0.0 };
        let pad_bottom = if code && next != Some(BlockKind::CodeBlock) { CODE_PAD * 0.8 } else { 0.0 };
        let heading_top = match block.kind {
            BlockKind::Heading(_) if s.rich && p > 0 => (base.size * 0.5).round(),
            _ => 0.0,
        };
        let box_y = y + heading_top;
        let text_y = box_y + pad_top;
        let box_h = pad_top + layout.height + pad_bottom;
        y = box_y + box_h;
        // Entre blocos de código seguidos não há espaço: viram uma caixa só.
        if p + 1 < n && s.rich && !(code && next == Some(BlockKind::CodeBlock)) {
            y += s.para_gap;
        }
        paras.push(Placed { start: doc.starts[p], y: text_y, x, box_y, box_h, block, marker, layout });
    }
    FlowLayout { paras, height: y, width, version: doc.version }
}

impl FlowLayout {
    pub(crate) fn height(&self) -> f32 {
        self.height
    }

    /// Parágrafo e linha onde o cursor em `i` aparece. Na quebra de linha, o cursor vai
    /// para o começo da linha de baixo.
    pub(crate) fn locate(&self, i: usize) -> (usize, usize) {
        let p = self.paras.partition_point(|x| x.start <= i).saturating_sub(1);
        let pl = &self.paras[p];
        let rel = i.saturating_sub(pl.start);
        let lines = &pl.layout.lines;
        let l = lines.iter().position(|l| rel < l.range.end).unwrap_or(lines.len() - 1);
        (p, l)
    }

    /// Índice (dentro da linha) do caractere cuja fronteira está em `rel`.
    fn char_index(text: &str, line_start: usize, rel: usize) -> usize {
        text[line_start..rel.max(line_start)].chars().count()
    }

    /// x (layout) da fronteira em `i` e a linha dela: (x, topo, altura).
    pub(crate) fn caret(&self, text: &str, i: usize) -> (f32, f32, f32) {
        let (p, l) = self.locate(i);
        let pl = &self.paras[p];
        let line = &pl.layout.lines[l];
        let rel = i.saturating_sub(pl.start).clamp(line.range.start, line.range.end);
        let ptext = &text[pl.start..];
        let k = Self::char_index(ptext, line.range.start, rel);
        let x = line.xs.get(k).copied().unwrap_or_else(|| line.width());
        (pl.x + line.dx + x, pl.y + line.y, line.h)
    }

    /// Byte mais perto de `x` na linha `l` do parágrafo `p`.
    pub(crate) fn index_in_line(&self, text: &str, p: usize, l: usize, x: f32) -> usize {
        let pl = &self.paras[p];
        let line = &pl.layout.lines[l];
        let x = x - pl.x - line.dx;
        let xs = &line.xs;
        // Fronteira mais próxima (busca pelo ponto médio entre vizinhas).
        let mut k = xs.partition_point(|&v| v < x);
        if k > 0 && (k == xs.len() || x - xs[k - 1] < xs[k] - x) {
            k -= 1;
        }
        let last_line = l + 1 == pl.layout.lines.len();
        let s = &text[pl.start + line.range.start..pl.start + line.range.end];
        let mut b = s.char_indices().nth(k).map_or(s.len(), |(b, _)| b);
        // Numa linha quebrada, o fim fica antes do espaço (senão o cursor iria para a de baixo).
        if !last_line && b == s.len() && b > 0 {
            b = crate::text_input::nav::prev_grapheme(s, b);
        }
        pl.start + line.range.start + b
    }

    /// Byte sob o ponto (layout). Acima do texto vai para o começo; abaixo, para o fim.
    pub(crate) fn index_at(&self, text: &str, x: f32, y: f32) -> usize {
        if y < 0.0 {
            return 0;
        }
        let p = self.paras.partition_point(|pl| pl.box_y <= y).saturating_sub(1);
        let pl = &self.paras[p];
        let lines = &pl.layout.lines;
        let l = lines.iter().position(|l| y < pl.y + l.y + l.h).unwrap_or(lines.len() - 1);
        if p + 1 == self.paras.len() && y > pl.box_y + pl.box_h + 4.0 && l + 1 == lines.len() {
            return text.len();
        }
        self.index_in_line(text, p, l, x)
    }

    /// Linha `delta` linhas acima/abaixo do cursor, no x `goal`. `None` = já na borda.
    pub(crate) fn vertical(&self, text: &str, i: usize, goal: f32, delta: isize) -> Option<usize> {
        let (mut p, mut l) = self.locate(i);
        let mut left = delta;
        while left != 0 {
            if left < 0 {
                if l > 0 {
                    l -= 1;
                } else if p > 0 {
                    p -= 1;
                    l = self.paras[p].layout.lines.len() - 1;
                } else {
                    break;
                }
                left += 1;
            } else {
                if l + 1 < self.paras[p].layout.lines.len() {
                    l += 1;
                } else if p + 1 < self.paras.len() {
                    p += 1;
                    l = 0;
                } else {
                    break;
                }
                left -= 1;
            }
        }
        if left == delta {
            return None;
        }
        Some(self.index_in_line(text, p, l, goal))
    }

    /// Começo e fim (bytes absolutos) da linha visual do cursor; o fim de uma linha
    /// quebrada fica antes do espaço onde ela quebrou.
    pub(crate) fn line_bounds(&self, text: &str, i: usize) -> Range<usize> {
        let (p, l) = self.locate(i);
        let pl = &self.paras[p];
        let line = &pl.layout.lines[l];
        let (a, mut b) = (pl.start + line.range.start, pl.start + line.range.end);
        if l + 1 < pl.layout.lines.len() && b > a {
            b = crate::text_input::nav::prev_grapheme(text, b);
        }
        a..b
    }

    /// Retângulos (x, y, w, h) da seleção `r`, uma por linha visual.
    pub(crate) fn selection_rects(&self, text: &str, r: Range<usize>, clip: Range<f32>, out: &mut Vec<(f32, f32, f32, f32)>) {
        if r.is_empty() {
            return;
        }
        let (p0, _) = self.locate(r.start);
        let (p1, _) = self.locate(r.end);
        for p in p0..=p1 {
            let pl = &self.paras[p];
            if pl.box_y > clip.end || pl.box_y + pl.box_h < clip.start {
                continue;
            }
            let nl = pl.layout.lines.len();
            for (li, line) in pl.layout.lines.iter().enumerate() {
                let (a, b) = (pl.start + line.range.start, pl.start + line.range.end);
                let (s, e) = (r.start.max(a), r.end.min(b));
                let tail = li + 1 == nl && r.end > b; // seleção passa do fim do parágrafo
                if s > e || (s == e && !tail) {
                    continue;
                }
                if s == b && li + 1 < nl {
                    continue;
                }
                let ptext = &text[pl.start..];
                let ks = Self::char_index(ptext, line.range.start, s - pl.start);
                let ke = Self::char_index(ptext, line.range.start, e - pl.start);
                let xa = line.xs.get(ks).copied().unwrap_or(0.0);
                let mut xb = line.xs.get(ke).copied().unwrap_or_else(|| line.width());
                if tail {
                    xb += 6.0;
                }
                out.push((pl.x + line.dx + xa, pl.y + line.y, (xb - xa).max(0.0), line.h));
            }
        }
    }

    /// Primeiro parágrafo cuja caixa alcança `y` (para pintar só o visível).
    pub(crate) fn first_visible(&self, y: f32) -> usize {
        self.paras.partition_point(|pl| pl.box_y + pl.box_h < y)
    }
}

/// Altura do conteúdo de um `flow_view` na largura `width` e a altura de uma linha
/// comum (para `min_lines`/`max_lines`).
pub(crate) fn flow_height(cache: &mut MeasureCache, m: &mut dyn TextMeasurer, d: &crate::element::FlowData, width: f32, base: &TextStyle) -> (f32, f32) {
    let text_h = cache.measure(m, " ", base, None).height;
    let line = (text_h * d.settings.line_height).round().max(text_h);
    let l = layout_flow(cache, m, &d.doc, width.max(8.0), base, &d.settings);
    (l.height.max(line), line)
}
