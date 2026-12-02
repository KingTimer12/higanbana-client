//! Conversões do documento rico: markdown (ida e volta, o subconjunto que o editor
//! sabe mostrar) e HTML (só ida). Cor e alinhamento não existem em markdown e se
//! perdem nele; o HTML leva tudo.
use super::doc::{Align, Attrs, Block, BlockKind, Doc, Run};
use super::state::RichTextState;
use crate::color::Color;
use std::fmt::Write;
use std::rc::Rc;

// ---------- markdown → documento ----------

/// Marca de início de bloco de uma linha: (bloco, resto da linha).
fn line_block(line: &str) -> (Block, &str) {
    let spaces = line.len() - line.trim_start_matches(' ').len();
    let indent = ((spaces / 2) as u8).min(super::doc::MAX_INDENT);
    let t = &line[spaces..];
    let with = |kind, rest| (Block { kind, indent, ..Block::default() }, rest);
    for (p, k) in [("- [ ] ", BlockKind::Todo(false)), ("- [x] ", BlockKind::Todo(true)), ("- [X] ", BlockKind::Todo(true)), ("* [ ] ", BlockKind::Todo(false)), ("* [x] ", BlockKind::Todo(true))] {
        if let Some(r) = t.strip_prefix(p) {
            return with(k, r);
        }
    }
    for p in ["- ", "* ", "+ "] {
        if let Some(r) = t.strip_prefix(p) {
            return with(BlockKind::Bullet, r);
        }
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && t[digits..].starts_with(". ") {
        return with(BlockKind::Numbered, &t[digits + 2..]);
    }
    for (p, k) in [("### ", BlockKind::Heading(3)), ("## ", BlockKind::Heading(2)), ("# ", BlockKind::Heading(1))] {
        if let Some(r) = t.strip_prefix(p) {
            return (Block::new(k), r);
        }
    }
    if let Some(r) = t.strip_prefix("> ").or_else(|| (t == ">").then_some("")) {
        return (Block::new(BlockKind::Quote), r);
    }
    (Block::default(), line.trim_start())
}

/// Marca que fecha mais adiante em `s`?
fn closes(s: &str, m: &str) -> bool {
    s.find(m).is_some_and(|i| i > 0)
}

/// Texto em linha com marcas → pedaços (texto, estilo).
fn inline(s: &str, out: &mut Vec<(String, Attrs)>) {
    let mut a = Attrs::default();
    let mut buf = String::new();
    let flush = |buf: &mut String, a: &Attrs, out: &mut Vec<(String, Attrs)>| {
        if !buf.is_empty() {
            out.push((std::mem::take(buf), a.clone()));
        }
    };
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().expect("char");
        if c == '\\' && rest.len() > 1 {
            let n = rest[1..].chars().next().expect("char");
            if "\\`*_~[]()#<>-+!.".contains(n) {
                buf.push(n);
                i += 1 + n.len_utf8();
                continue;
            }
        }
        if c == '`'
            && let Some(end) = rest[1..].find('`') {
                flush(&mut buf, &a, out);
                let mut code = a.clone();
                code.code = true;
                out.push((rest[1..1 + end].to_owned(), code));
                i += end + 2;
                continue;
            }
        if c == '['
            && let Some(close) = rest.find("](")
                && let Some(end) = rest[close + 2..].find(')') {
                    let label = &rest[1..close];
                    let url: Rc<str> = rest[close + 2..close + 2 + end].into();
                    flush(&mut buf, &a, out);
                    let mut inner = Vec::new();
                    inline(label, &mut inner);
                    for (t, mut x) in inner {
                        x.bold |= a.bold;
                        x.italic |= a.italic;
                        x.strike |= a.strike;
                        x.link = Some(url.clone());
                        out.push((t, x));
                    }
                    i += close + 2 + end + 1;
                    continue;
                }
        let tag = |t: &str| rest.starts_with(t);
        if tag("<u>") || tag("</u>") {
            flush(&mut buf, &a, out);
            a.underline = tag("<u>");
            i += if a.underline { 3 } else { 4 };
            continue;
        }
        let mut toggled = false;
        for (m, which) in [("**", 0), ("__", 0), ("~~", 2), ("*", 1), ("_", 1)] {
            if !rest.starts_with(m) {
                continue;
            }
            let on = match which {
                0 => a.bold,
                1 => a.italic,
                _ => a.strike,
            };
            // `_` dentro de palavra é literal (nome_de_variavel).
            if m == "_" && s[..i].chars().last().is_some_and(char::is_alphanumeric) && !on {
                break;
            }
            if !on && !closes(&rest[m.len()..], m) {
                break;
            }
            flush(&mut buf, &a, out);
            match which {
                0 => a.bold = !on,
                1 => a.italic = !on,
                _ => a.strike = !on,
            }
            i += m.len();
            toggled = true;
            break;
        }
        if toggled {
            continue;
        }
        buf.push(c);
        i += c.len_utf8();
    }
    flush(&mut buf, &a, out);
}

/// Monta o documento a partir de markdown.
pub(crate) fn parse(md: &str) -> Doc {
    let md = md.replace("\r\n", "\n");
    let mut paras: Vec<(Block, Vec<(String, Attrs)>)> = Vec::new();
    let mut in_code = false;
    let mut joinable = false; // a linha anterior era um parágrafo comum que pode continuar
    for line in md.split('\n') {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            joinable = false;
            continue;
        }
        if in_code {
            paras.push((Block::new(BlockKind::CodeBlock), vec![(line.to_owned(), Attrs::default())]));
            continue;
        }
        if line.trim().is_empty() {
            joinable = false;
            continue;
        }
        let (block, rest) = line_block(line);
        let mut pieces = Vec::new();
        inline(rest.trim_end(), &mut pieces);
        if block.kind == BlockKind::Paragraph && joinable
            && let Some((_, prev)) = paras.last_mut() {
                prev.push((" ".into(), Attrs::default()));
                prev.extend(pieces);
                continue;
            }
        joinable = matches!(block.kind, BlockKind::Paragraph);
        paras.push((block, pieces));
    }
    if paras.is_empty() {
        return Doc::default();
    }
    let mut d = Doc { text: String::new(), runs: Vec::new(), blocks: Vec::new(), starts: Vec::new(), version: 0 };
    for (k, (block, pieces)) in paras.into_iter().enumerate() {
        if k > 0 {
            d.text.push('\n');
            push_run(&mut d.runs, 1, Rc::default());
        }
        d.blocks.push(block);
        for (t, a) in pieces {
            d.text.push_str(&t);
            push_run(&mut d.runs, t.len(), Rc::new(a));
        }
    }
    d.starts = std::iter::once(0).chain(d.text.match_indices('\n').map(|(i, _)| i + 1)).collect();
    d
}

fn push_run(runs: &mut Vec<Run>, len: usize, attrs: Rc<Attrs>) {
    if len == 0 {
        return;
    }
    match runs.last_mut() {
        Some(last) if last.attrs == attrs => last.len += len,
        _ => runs.push(Run { len, attrs }),
    }
}

// ---------- documento → markdown ----------

fn escape_md(s: &str, out: &mut String) {
    for c in s.chars() {
        if "\\`*_~[]".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
}

/// Estilo que o markdown enxerga (sem cores).
fn md_key(a: &Attrs) -> Attrs {
    Attrs { bold: a.bold, italic: a.italic, underline: a.underline, strike: a.strike, code: a.code, link: a.link.clone(), ..Attrs::default() }
}

fn md_inline(d: &Doc, p: usize, out: &mut String) {
    let r = d.para_range(p);
    let mut pieces: Vec<(String, Attrs)> = Vec::new();
    for (x, a) in d.runs_in(r) {
        let k = md_key(a);
        match pieces.last_mut() {
            Some((t, pa)) if *pa == k => t.push_str(&d.text[x]),
            _ => pieces.push((d.text[x].to_owned(), k)),
        }
    }
    let mut k = 0;
    while k < pieces.len() {
        // Trechos seguidos do mesmo link viram um link só.
        if let Some(url) = pieces[k].1.link.clone() {
            out.push('[');
            while k < pieces.len() && pieces[k].1.link.as_ref() == Some(&url) {
                md_piece(&pieces[k].0, &pieces[k].1, out);
                k += 1;
            }
            let _ = write!(out, "]({url})");
            continue;
        }
        md_piece(&pieces[k].0, &pieces[k].1, out);
        k += 1;
    }
}

fn md_piece(t: &str, a: &Attrs, out: &mut String) {
    // Código vai inteiro (espaços fazem parte dele).
    if a.code {
        let _ = write!(out, "`{t}`");
        return;
    }
    // Espaços nas pontas ficam fora das marcas (`** x**` não é negrito).
    let core = t.trim();
    if core.is_empty() {
        out.push_str(t);
        return;
    }
    let lead = &t[..t.len() - t.trim_start().len()];
    let trail = &t[t.trim_end().len()..];
    out.push_str(lead);
    let marks: Vec<&str> = [(a.underline, "<u>"), (a.bold, "**"), (a.italic, "*"), (a.strike, "~~")].iter().filter(|(on, _)| *on).map(|(_, m)| *m).collect();
    for m in &marks {
        out.push_str(m);
    }
    escape_md(core, out);
    for m in marks.iter().rev() {
        out.push_str(if *m == "<u>" { "</u>" } else { m });
    }
    out.push_str(trail);
}

/// Markdown do documento.
pub(crate) fn to_markdown(d: &Doc) -> String {
    let mut out = String::new();
    let mut counters = [0u32; 8];
    let n = d.para_count();
    for p in 0..n {
        let b = d.blocks[p];
        let prev = (p > 0).then(|| d.blocks[p - 1].kind);
        let next = (p + 1 < n).then(|| d.blocks[p + 1].kind);
        let pad = "  ".repeat(b.indent as usize);
        let lvl = b.indent as usize % counters.len();
        match b.kind {
            BlockKind::Numbered => {
                counters[lvl] += 1;
                counters[lvl + 1..].iter_mut().for_each(|c| *c = 0);
            }
            k if k.is_list() => counters[lvl..].iter_mut().for_each(|c| *c = 0),
            _ => counters = [0; 8],
        }
        match b.kind {
            BlockKind::CodeBlock => {
                if prev != Some(BlockKind::CodeBlock) {
                    out.push_str("```\n");
                }
                out.push_str(&d.text[d.para_range(p)]);
                out.push('\n');
                if next != Some(BlockKind::CodeBlock) {
                    out.push_str("```\n");
                }
            }
            kind => {
                match kind {
                    BlockKind::Heading(l) => {
                        out.push_str(&"#".repeat(l.clamp(1, 3) as usize));
                        out.push(' ');
                    }
                    BlockKind::Bullet => {
                        let _ = write!(out, "{pad}- ");
                    }
                    BlockKind::Numbered => {
                        let _ = write!(out, "{pad}{}. ", counters[lvl]);
                    }
                    BlockKind::Todo(done) => {
                        let _ = write!(out, "{pad}- [{}] ", if done { 'x' } else { ' ' });
                    }
                    BlockKind::Quote => out.push_str("> "),
                    _ => {}
                }
                md_inline(d, p, &mut out);
                out.push('\n');
            }
        }
        // Linha em branco entre blocos que não são continuação um do outro.
        if let Some(nk) = next {
            let same_group = (b.kind.is_list() && nk.is_list()) || (b.kind == BlockKind::Quote && nk == BlockKind::Quote) || (b.kind == BlockKind::CodeBlock && nk == BlockKind::CodeBlock);
            if !same_group {
                out.push('\n');
            }
        }
    }
    while out.ends_with('\n') {
        out.pop();
    }
    out
}

// ---------- documento → HTML ----------

fn escape_html(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

fn css(c: Color) -> String {
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    if c.a >= 1.0 {
        format!("#{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b))
    } else {
        format!("rgba({},{},{},{:.2})", b(c.r), b(c.g), b(c.b), c.a)
    }
}

/// URL segura para `href`: http, https, mailto ou relativa. Outros esquemas
/// (`javascript:`, `data:`, `vbscript:`...) não viram link no HTML.
pub(crate) fn safe_url(u: &str) -> bool {
    let clean: String = u.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>().to_ascii_lowercase();
    match clean.find(':') {
        Some(i) if !clean[..i].contains(['/', '?', '#']) => ["http", "https", "mailto"].contains(&&clean[..i]),
        _ => true,
    }
}

fn html_inline(d: &Doc, p: usize, out: &mut String) {
    for (x, a) in d.runs_in(d.para_range(p)) {
        let mut open: Vec<&str> = Vec::new();
        if let Some(u) = a.link.as_ref().filter(|u| safe_url(u)) {
            out.push_str("<a href=\"");
            escape_html(u, out);
            out.push_str("\">");
            open.push("</a>");
        }
        let mut style = String::new();
        if let Some(c) = a.color {
            let _ = write!(style, "color:{};", css(c));
        }
        if let Some(c) = a.background {
            let _ = write!(style, "background:{};", css(c));
        }
        if !style.is_empty() {
            let _ = write!(out, "<span style=\"{style}\">");
            open.push("</span>");
        }
        for (on, o, c) in [(a.bold, "<strong>", "</strong>"), (a.italic, "<em>", "</em>"), (a.underline, "<u>", "</u>"), (a.strike, "<s>", "</s>"), (a.code, "<code>", "</code>")] {
            if on {
                out.push_str(o);
                open.push(c);
            }
        }
        escape_html(&d.text[x], out);
        for c in open.iter().rev() {
            out.push_str(c);
        }
    }
}

pub(crate) fn to_html(d: &Doc) -> String {
    let mut out = String::new();
    let n = d.para_count();
    let mut p = 0;
    while p < n {
        let b = d.blocks[p];
        let align = match b.align {
            Align::Left => String::new(),
            Align::Center => " style=\"text-align:center\"".into(),
            Align::Right => " style=\"text-align:right\"".into(),
        };
        match b.kind {
            BlockKind::CodeBlock => {
                out.push_str("<pre><code>");
                let mut first = true;
                while p < n && d.blocks[p].kind == BlockKind::CodeBlock {
                    if !first {
                        out.push('\n');
                    }
                    escape_html(&d.text[d.para_range(p)], &mut out);
                    first = false;
                    p += 1;
                }
                out.push_str("</code></pre>\n");
                continue;
            }
            k if k.is_list() => {
                let tag = if k == BlockKind::Numbered { "ol" } else { "ul" };
                let _ = writeln!(out, "<{tag}>");
                while p < n && d.blocks[p].kind.same(k) {
                    let bp = d.blocks[p];
                    let margin = if bp.indent > 0 { format!(" style=\"margin-left:{}em\"", bp.indent as u32 * 2) } else { String::new() };
                    let _ = write!(out, "<li{margin}>");
                    if let BlockKind::Todo(done) = bp.kind {
                        let _ = write!(out, "<input type=\"checkbox\" disabled{}> ", if done { " checked" } else { "" });
                    }
                    html_inline(d, p, &mut out);
                    out.push_str("</li>\n");
                    p += 1;
                }
                let _ = writeln!(out, "</{tag}>");
                continue;
            }
            BlockKind::Heading(l) => {
                let l = l.clamp(1, 3);
                let _ = write!(out, "<h{l}{align}>");
                html_inline(d, p, &mut out);
                let _ = writeln!(out, "</h{l}>");
            }
            BlockKind::Quote => {
                let _ = write!(out, "<blockquote{align}>");
                html_inline(d, p, &mut out);
                out.push_str("</blockquote>\n");
            }
            _ => {
                let _ = write!(out, "<p{align}>");
                html_inline(d, p, &mut out);
                out.push_str("</p>\n");
            }
        }
        p += 1;
    }
    out
}

impl RichTextState {
    /// Documento a partir de markdown (títulos, listas, tarefas, citações, blocos de
    /// código, negrito, itálico, riscado, código, links e `<u>`).
    pub fn from_markdown(md: &str) -> Self {
        let mut s = Self::new();
        s.reset(parse(md));
        s.set_caret(0, false);
        s
    }

    /// Troca o conteúdo por markdown (zera o histórico).
    pub fn set_markdown(&mut self, md: &str) {
        let mut d = parse(md);
        d.version = self.version() + 1;
        self.reset(d);
    }

    pub fn to_markdown(&self) -> String {
        to_markdown(&self.doc)
    }

    pub fn to_html(&self) -> String {
        to_html(&self.doc)
    }
}
