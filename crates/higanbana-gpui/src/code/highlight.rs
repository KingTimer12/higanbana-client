//! Realce de sintaxe: fichas (`Token`) produzidas por um `Highlighter` e cores por
//! tipo de ficha (`SyntaxTheme`). `Language` é um léxico configurável (palavras-chave,
//! comentários, strings) que cobre SQL e linguagens parecidas; para outra gramática,
//! implemente `Highlighter`.
use crate::color::Color;
use crate::theme::Theme;
use std::borrow::Cow;
use std::collections::HashSet;

/// Tipo de ficha. `Custom(n)` usa `SyntaxTheme::custom[n]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Keyword,
    Type,
    Function,
    String,
    Number,
    Comment,
    Operator,
    Punctuation,
    Identifier,
    QuotedIdentifier,
    Parameter,
    Constant,
    Custom(u8),
}

/// Trecho `start..end` (bytes) de um tipo. 12 bytes: o vetor de fichas de um
/// arquivo grande cabe bem no cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub start: u32,
    pub end: u32,
    pub kind: TokenKind,
}

impl Token {
    pub fn new(range: std::ops::Range<usize>, kind: TokenKind) -> Self {
        Self { start: range.start as u32, end: range.end as u32, kind }
    }
}

/// Fonte das fichas e das regras de edição de uma linguagem.
pub trait Highlighter {
    /// Empurra em `out` as fichas de `text` (o resto é pintado como texto comum).
    /// Fora de ordem ou sobrepostas são aceitas, mas custam uma ordenação.
    fn highlight(&self, text: &str, out: &mut Vec<Token>);

    /// Prefixo do comentário de linha (Ctrl+/).
    fn line_comment(&self) -> Option<&str> {
        None
    }

    /// Faz parte de uma palavra (duplo clique, palavra do autocompletar)?
    fn word_char(&self, c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    /// Pares fechados automaticamente ao digitar a abertura.
    fn pairs(&self) -> &[(char, char)] {
        &[('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')]
    }
}

/// Texto puro: sem fichas.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlainText;

impl Highlighter for PlainText {
    fn highlight(&self, _: &str, _: &mut Vec<Token>) {}
}

/// Cor e estilo de um tipo de ficha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TokenStyle {
    pub color: Color,
    pub italic: bool,
    pub bold: bool,
}

impl TokenStyle {
    pub const fn new(color: Color) -> Self {
        Self { color, italic: false, bold: false }
    }

    pub const fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
}

/// Estilo de cada tipo de ficha. `None` = cor do texto.
#[derive(Debug, Clone, PartialEq)]
pub struct SyntaxTheme {
    pub keyword: Option<TokenStyle>,
    pub ty: Option<TokenStyle>,
    pub function: Option<TokenStyle>,
    pub string: Option<TokenStyle>,
    pub number: Option<TokenStyle>,
    pub comment: Option<TokenStyle>,
    pub operator: Option<TokenStyle>,
    pub punctuation: Option<TokenStyle>,
    pub identifier: Option<TokenStyle>,
    pub quoted_identifier: Option<TokenStyle>,
    pub parameter: Option<TokenStyle>,
    pub constant: Option<TokenStyle>,
    /// Estilos de `TokenKind::Custom(n)`.
    pub custom: Vec<TokenStyle>,
}

impl SyntaxTheme {
    /// Cores tiradas das cores-base do tema (claro ou escuro).
    pub fn from_theme(t: &Theme) -> Self {
        let b = &t.base;
        let pick = |dark: Color, light: Color| Some(TokenStyle::new(if t.dark { dark } else { light }));
        Self {
            keyword: pick(b.magenta_light, b.magenta).map(TokenStyle::bold),
            ty: pick(b.cyan_light, b.cyan),
            function: pick(b.blue_light, b.blue),
            string: pick(b.green_light, b.green),
            number: pick(b.yellow_light, b.yellow),
            comment: Some(TokenStyle::new(t.muted_foreground).italic()),
            operator: Some(TokenStyle::new(t.foreground.alpha(0.75))),
            punctuation: Some(TokenStyle::new(t.muted_foreground)),
            identifier: None,
            quoted_identifier: pick(b.yellow_light, b.yellow),
            parameter: pick(b.red_light, b.red),
            constant: pick(b.cyan_light, b.cyan).map(TokenStyle::bold),
            custom: Vec::new(),
        }
    }

    pub fn style(&self, kind: TokenKind) -> Option<TokenStyle> {
        match kind {
            TokenKind::Keyword => self.keyword,
            TokenKind::Type => self.ty,
            TokenKind::Function => self.function,
            TokenKind::String => self.string,
            TokenKind::Number => self.number,
            TokenKind::Comment => self.comment,
            TokenKind::Operator => self.operator,
            TokenKind::Punctuation => self.punctuation,
            TokenKind::Identifier => self.identifier,
            TokenKind::QuotedIdentifier => self.quoted_identifier,
            TokenKind::Parameter => self.parameter,
            TokenKind::Constant => self.constant,
            TokenKind::Custom(n) => self.custom.get(n as usize).copied(),
        }
    }
}

impl Default for SyntaxTheme {
    fn default() -> Self {
        Self::from_theme(&Theme::dark())
    }
}

/// Léxico configurável: palavras classificadas por lista, comentários, strings,
/// identificadores entre aspas, números e parâmetros.
///
/// ```ignore
/// let lang = Language::new("ini").line_comment(";").keywords(["true", "false"]).strings(['"']);
/// ```
#[derive(Debug, Clone)]
pub struct Language {
    pub name: Cow<'static, str>,
    keywords: HashSet<Box<str>>,
    types: HashSet<Box<str>>,
    functions: HashSet<Box<str>>,
    constants: HashSet<Box<str>>,
    case_insensitive: bool,
    line_comment: Option<Cow<'static, str>>,
    block_comment: Option<(Cow<'static, str>, Cow<'static, str>)>,
    strings: Vec<char>,
    quoted: Vec<(char, char)>,
    /// Escape dentro de strings (`\`); aspas dobradas sempre escapam.
    escape: Option<char>,
    /// `$1`, `:nome`, `@nome`, `?`.
    params: bool,
    pairs: Vec<(char, char)>,
    extra_word: Vec<char>,
    plain_members: bool,
    prefixes: Vec<(char, TokenKind)>,
}

impl Language {
    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self {
            name: name.into(),
            keywords: HashSet::new(),
            types: HashSet::new(),
            functions: HashSet::new(),
            constants: HashSet::new(),
            case_insensitive: false,
            line_comment: None,
            block_comment: None,
            strings: vec!['"', '\''],
            quoted: Vec::new(),
            escape: Some('\\'),
            params: false,
            pairs: vec![('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')],
            extra_word: Vec::new(),
            plain_members: false,
            prefixes: Vec::new(),
        }
    }

    fn word_set<'a>(&self, words: impl IntoIterator<Item = &'a str>) -> Vec<Box<str>> {
        let lower = self.case_insensitive;
        words.into_iter().map(|w| if lower { w.to_ascii_lowercase().into() } else { w.into() }).collect()
    }

    /// Palavras sem diferença de maiúsculas (SQL). Chame antes de dar as listas.
    pub fn case_insensitive(mut self) -> Self {
        self.case_insensitive = true;
        self
    }

    pub fn keywords<'a>(mut self, words: impl IntoIterator<Item = &'a str>) -> Self {
        let set = self.word_set(words);
        self.keywords.extend(set);
        self
    }

    pub fn types<'a>(mut self, words: impl IntoIterator<Item = &'a str>) -> Self {
        let set = self.word_set(words);
        self.types.extend(set);
        self
    }

    /// Funções conhecidas (qualquer palavra seguida de `(` também vira função).
    pub fn functions<'a>(mut self, words: impl IntoIterator<Item = &'a str>) -> Self {
        let set = self.word_set(words);
        self.functions.extend(set);
        self
    }

    pub fn constants<'a>(mut self, words: impl IntoIterator<Item = &'a str>) -> Self {
        let set = self.word_set(words);
        self.constants.extend(set);
        self
    }

    pub fn line_comment(mut self, prefix: impl Into<Cow<'static, str>>) -> Self {
        self.line_comment = Some(prefix.into());
        self
    }

    pub fn block_comment(mut self, open: impl Into<Cow<'static, str>>, close: impl Into<Cow<'static, str>>) -> Self {
        self.block_comment = Some((open.into(), close.into()));
        self
    }

    /// Aspas que delimitam strings.
    pub fn strings(mut self, quotes: impl IntoIterator<Item = char>) -> Self {
        self.strings = quotes.into_iter().collect();
        self
    }

    /// Delimitadores de identificador (`"nome"`, `` `nome` ``, `[nome]`).
    pub fn quoted_identifiers(mut self, pairs: impl IntoIterator<Item = (char, char)>) -> Self {
        self.quoted = pairs.into_iter().collect();
        self
    }

    pub fn escape(mut self, c: Option<char>) -> Self {
        self.escape = c;
        self
    }

    pub fn parameters(mut self, on: bool) -> Self {
        self.params = on;
        self
    }

    pub fn auto_pairs(mut self, pairs: impl IntoIterator<Item = (char, char)>) -> Self {
        self.pairs = pairs.into_iter().collect();
        self
    }

    /// Caracteres de palavra além de letras, dígitos e `_`.
    pub fn word_chars(mut self, chars: impl IntoIterator<Item = char>) -> Self {
        self.extra_word = chars.into_iter().collect();
        self
    }

    /// Palavra depois de `.` é membro (`db.new`, `x.delete()`), não palavra-chave, tipo nem
    /// constante; chamada continua função. Padrão: não.
    pub fn plain_members(mut self, on: bool) -> Self {
        self.plain_members = on;
        self
    }

    /// Palavras que começam com `prefix` ganham `kind` (`$match`, `@Override`); o prefixo passa
    /// a fazer parte da palavra. Vale também para string usada como chave (`"$match": ...`),
    /// mas não para string que é valor.
    pub fn prefixed(mut self, prefix: char, kind: TokenKind) -> Self {
        self.prefixes.push((prefix, kind));
        self
    }

    /// Tipo de `w` pelo prefixo. O prefixo sozinho é uma palavra comum.
    fn prefix_kind(&self, w: &str) -> Option<TokenKind> {
        let first = w.chars().next()?;
        self.prefixes.iter().find(|(p, _)| *p == first && w.len() > p.len_utf8()).map(|(_, k)| *k)
    }

    /// SQL (padrão ANSI com extras comuns de PostgreSQL, MySQL e SQLite).
    pub fn sql() -> Self {
        Self::new("sql")
            .case_insensitive()
            .keywords(SQL_KEYWORDS.split_ascii_whitespace())
            .types(SQL_TYPES.split_ascii_whitespace())
            .functions(SQL_FUNCTIONS.split_ascii_whitespace())
            .constants(["null", "true", "false", "current_date", "current_time", "current_timestamp"])
            .line_comment("--")
            .block_comment("/*", "*/")
            .strings(['\''])
            .quoted_identifiers([('"', '"'), ('`', '`')])
            .escape(None)
            .parameters(true)
            .auto_pairs([('(', ')'), ('[', ']'), ('\'', '\''), ('"', '"'), ('`', '`')])
    }

    /// Classe da palavra `w` (`called` = seguida de `(`). Sem alocar: minúsculas
    /// num buffer na pilha.
    fn classify(&self, w: &str, called: bool) -> Option<TokenKind> {
        let mut buf = [0u8; 48];
        let key = if self.case_insensitive && w.len() <= buf.len() && w.is_ascii() {
            let b = &mut buf[..w.len()];
            b.copy_from_slice(w.as_bytes());
            b.make_ascii_lowercase();
            std::str::from_utf8(b).ok()?
        } else if self.case_insensitive {
            return None;
        } else {
            w
        };
        if called && self.functions.contains(key) {
            Some(TokenKind::Function)
        } else if self.constants.contains(key) {
            Some(TokenKind::Constant)
        } else if self.keywords.contains(key) {
            Some(TokenKind::Keyword)
        } else if self.types.contains(key) {
            Some(TokenKind::Type)
        } else if self.functions.contains(key) {
            Some(TokenKind::Function)
        } else {
            None
        }
    }

    fn is_word(&self, c: char) -> bool {
        c.is_alphanumeric() || c == '_' || self.extra_word.contains(&c) || self.prefixes.iter().any(|(p, _)| *p == c)
    }
}

impl Highlighter for Language {
    fn highlight(&self, text: &str, out: &mut Vec<Token>) {
        let b = text.as_bytes();
        let n = b.len();
        let mut i = 0usize;
        // A ficha anterior foi um `.` de acesso a membro (e não o `...`).
        let mut member = false;
        let push = |out: &mut Vec<Token>, s: usize, e: usize, k: TokenKind| out.push(Token::new(s..e, k));
        while i < n {
            let rest = &text[i..];
            let c = rest.chars().next().expect("i em fronteira");
            if c.is_whitespace() {
                i += c.len_utf8();
                continue;
            }
            let after_dot = std::mem::replace(&mut member, false) && self.plain_members;
            if self.line_comment.as_deref().is_some_and(|p| rest.starts_with(p)) {
                let end = rest.find('\n').map_or(n, |k| i + k);
                push(out, i, end, TokenKind::Comment);
                i = end;
                continue;
            }
            if let Some((open, close)) = self.block_comment.as_ref().filter(|(o, _)| rest.starts_with(o.as_ref())) {
                let body = i + open.len();
                let end = text[body..].find(close.as_ref()).map_or(n, |k| body + k + close.len());
                push(out, i, end, TokenKind::Comment);
                i = end;
                continue;
            }
            if self.strings.contains(&c) {
                let end = scan_quoted(text, i, c, self.escape);
                // Sem prefixos nem olha o que vem depois da string.
                let key = self.prefix_kind(&text[i + c.len_utf8()..end]).filter(|_| text[end..].trim_start().starts_with(':'));
                push(out, i, end, key.unwrap_or(TokenKind::String));
                i = end;
                continue;
            }
            if let Some(&(_, close)) = self.quoted.iter().find(|(o, _)| *o == c) {
                let end = scan_quoted(text, i, close, None);
                push(out, i, end, TokenKind::QuotedIdentifier);
                i = end;
                continue;
            }
            if c.is_ascii_digit() || (c == '.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
                let end = scan_number(b, i);
                push(out, i, end, TokenKind::Number);
                i = end;
                continue;
            }
            if self.params {
                let next = rest[c.len_utf8()..].chars().next();
                let param_end = match c {
                    '$' if next.is_some_and(|d| d.is_ascii_digit()) => Some(i + 1 + digits(&b[i + 1..])),
                    ':' | '@' if next.is_some_and(|d| d.is_alphabetic() || d == '_') => {
                        Some(i + 1 + rest[1..].find(|d: char| !self.is_word(d)).unwrap_or(rest.len() - 1))
                    }
                    '?' => Some(i + 1),
                    _ => None,
                };
                // `::tipo` (cast do PostgreSQL) não é parâmetro.
                let cast = c == ':' && i > 0 && b[i - 1] == b':';
                if let Some(end) = param_end.filter(|_| !cast) {
                    push(out, i, end, TokenKind::Parameter);
                    i = end;
                    continue;
                }
            }
            if self.is_word(c) {
                let end = rest.find(|d: char| !self.is_word(d)).map_or(n, |k| i + k);
                let word = &text[i..end];
                let called = text[end..].trim_start_matches([' ', '\t']).starts_with('(');
                let known = if after_dot { None } else { self.classify(word, called) };
                let kind = match self.prefix_kind(word).or(known) {
                    Some(k) => k,
                    None if called => TokenKind::Function,
                    None => TokenKind::Identifier,
                };
                push(out, i, end, kind);
                i = end;
                continue;
            }
            let kind = if "(),;.[]{}".contains(c) { TokenKind::Punctuation } else { TokenKind::Operator };
            member = c == '.' && !text[..i].ends_with('.');
            // Operadores seguidos viram uma ficha só (`<=`, `||`, `->>`).
            let mut end = i + c.len_utf8();
            if kind == TokenKind::Operator {
                while let Some(d) = text[end..].chars().next().filter(|d| "+-*/%=<>!|&^~#".contains(*d)) {
                    end += d.len_utf8();
                }
            }
            push(out, i, end, kind);
            i = end;
        }
    }

    fn line_comment(&self) -> Option<&str> {
        self.line_comment.as_deref()
    }

    fn word_char(&self, c: char) -> bool {
        self.is_word(c)
    }

    fn pairs(&self) -> &[(char, char)] {
        &self.pairs
    }
}

fn digits(b: &[u8]) -> usize {
    b.iter().take_while(|c| c.is_ascii_digit()).count()
}

/// Fim (exclusivo) da string que abre em `i` com `quote`. Aspas dobradas escapam;
/// sem fechamento vai até o fim do texto.
fn scan_quoted(text: &str, i: usize, close: char, escape: Option<char>) -> usize {
    let mut it = text[i..].char_indices().skip(1).peekable();
    while let Some((k, c)) = it.next() {
        if Some(c) == escape {
            it.next();
        } else if c == close {
            if it.peek().is_some_and(|(_, d)| *d == close) {
                it.next();
            } else {
                return i + k + c.len_utf8();
            }
        }
    }
    text.len()
}

/// Número: hex `0x..`, decimal com ponto e expoente.
fn scan_number(b: &[u8], i: usize) -> usize {
    let mut k = i;
    if b[k] == b'0' && b.get(k + 1).is_some_and(|c| *c == b'x' || *c == b'X') {
        k += 2;
        while b.get(k).is_some_and(u8::is_ascii_hexdigit) {
            k += 1;
        }
        return k;
    }
    k += digits(&b[k..]);
    if b.get(k) == Some(&b'.') {
        k += 1 + digits(&b[k + 1..]);
    }
    if b.get(k).is_some_and(|c| *c == b'e' || *c == b'E') {
        let sign = usize::from(b.get(k + 1).is_some_and(|c| *c == b'+' || *c == b'-'));
        let d = digits(&b[(k + 1 + sign).min(b.len())..]);
        if d > 0 {
            k += 1 + sign + d;
        }
    }
    k
}

const SQL_KEYWORDS: &str = "
add all alter analyze and any as asc begin between by cascade case cast check collate column commit
constraint create cross database default delete desc distinct do drop else end except exists explain
fetch for foreign from full grant group having if ilike in index inner insert intersect into is join
key left like limit natural not nulls of offset on or order outer over partition primary procedure
recursive references rename replace returning revoke right rollback row rows savepoint schema select
set table temp temporary then to transaction trigger truncate union unique update using vacuum values
view when where window with without lateral materialized sequence function returns language
conflict nothing extension owner role user grant privileges execute declare cursor loop while
";

const SQL_TYPES: &str = "
bigint bigserial binary bit blob bool boolean bytea char character date datetime decimal double
float float4 float8 int int2 int4 int8 integer interval json jsonb money numeric real serial
smallint smallserial text time timestamp timestamptz tinyint uuid varchar varbinary xml year
";

const SQL_FUNCTIONS: &str = "
abs avg ceil coalesce concat count date_trunc extract floor greatest least length lower max min
now nullif round row_number rank dense_rank lag lead sum substr substring trim upper to_char
to_date to_timestamp array_agg string_agg json_agg jsonb_agg generate_series random replace
";
