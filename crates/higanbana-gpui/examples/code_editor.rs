//! Editor SQL com o `CodeEditor`: realce, autocompletar de palavras-chave, tabelas e
//! colunas (`tabela.` lista as colunas), snippets de funções, dica do mouse,
//! assinatura do parâmetro atual, diagnóstico de tabela desconhecida, busca
//! (Ctrl+F / Ctrl+H), ir para linha (Ctrl+G), Ctrl+D, formatar (Shift+Alt+F põe as
//! palavras-chave em maiúsculas), zoom (Ctrl+= / Ctrl+- / Ctrl+0), régua na coluna 80
//! e Ctrl+Enter para "executar" a instrução sob o cursor.
//!
//! `cargo run -p higanbana-gpui --example code_editor` (`HGUI_DEMO_OPEN=1` já abre a lista).
use higanbana_gpui::code::{Completion, CompletionItem, CompletionKind, CompletionRequest, Diagnostic, Highlighter, HoverInfo, Language, Signature, TokenKind};
use higanbana_gpui::components::{CodeEditor, Component};
use higanbana_gpui::prelude::*;
use higanbana_gpui::size;

/// Catálogo de mentira: tabela e colunas com tipo.
const TABLES: [(&str, &[(&str, &str)]); 3] = [
    ("users", &[("id", "bigint"), ("name", "text"), ("email", "text"), ("created_at", "timestamptz")]),
    ("orders", &[("id", "bigint"), ("user_id", "bigint"), ("total", "numeric(10,2)"), ("status", "text"), ("created_at", "timestamptz")]),
    ("products", &[("id", "bigint"), ("title", "text"), ("price", "numeric(10,2)")]),
];

const FUNCTIONS: [(&str, &str, &str); 5] = [
    ("count", "count(${1:expr})", "count(expr)"),
    ("round", "round(${1:number}, ${2:decimals})", "round(number, decimals)"),
    ("coalesce", "coalesce(${1:value}, ${2:fallback})", "coalesce(value, fallback)"),
    ("date_trunc", "date_trunc('${1:day}', ${2:ts})", "date_trunc(unit, ts)"),
    ("sum", "sum(${1:expr})", "sum(expr)"),
];

const KEYWORDS: [&str; 16] =
    ["SELECT", "FROM", "WHERE", "JOIN", "LEFT JOIN", "GROUP BY", "ORDER BY", "LIMIT", "INSERT INTO", "VALUES", "UPDATE", "SET", "DELETE", "AND", "OR", "AS"];

const SAMPLE: &str = "-- Ctrl+Espaço completa, Ctrl+Enter executa, Ctrl+/ comenta, Ctrl+F busca
SELECT u.name, count(o.id) AS pedidos, round(sum(o.total), 2)
FROM users u
LEFT JOIN orders o ON o.user_id = u.id
WHERE o.status = 'pago' AND o.created_at > now() - interval '30 days'
GROUP BY u.name
ORDER BY pedidos DESC
LIMIT 20;

SELECT * FROM clientes WHERE id = $1;
";

struct Demo {
    sql: CodeEditorState,
    status: String,
}

fn columns(table: &str) -> Option<&'static [(&'static str, &'static str)]> {
    TABLES.iter().find(|(t, _)| t.eq_ignore_ascii_case(table)).map(|(_, c)| *c)
}

/// Apelido `u` → tabela `users` (procura `FROM/JOIN tabela apelido`).
fn resolve(text: &str, name: &str) -> Option<&'static str> {
    let words: Vec<&str> = text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|w| !w.is_empty()).collect();
    words.windows(2).find_map(|w| {
        let table = TABLES.iter().find(|(t, _)| t.eq_ignore_ascii_case(w[0]))?.0;
        (w[1].eq_ignore_ascii_case(name) || table.eq_ignore_ascii_case(name)).then_some(table)
    })
}

fn complete(req: &CompletionRequest) -> Option<Completion> {
    let before = &req.text[..req.word.start];
    // `apelido.` → colunas da tabela.
    if let Some(head) = before.strip_suffix('.') {
        let alias_start = head.rfind(|c: char| !c.is_alphanumeric() && c != '_').map_or(0, |i| i + 1);
        let table = resolve(req.text, &head[alias_start..])?;
        let items = columns(table)?.iter().map(|(c, ty)| CompletionItem::new(*c, CompletionKind::Column).detail(*ty)).collect();
        return Some(Completion::new(items));
    }
    if req.prefix().is_empty() && req.trigger != higanbana_gpui::code::CompletionTrigger::Invoked {
        return None;
    }
    let mut items: Vec<CompletionItem> = KEYWORDS.iter().map(|k| CompletionItem::new(*k, CompletionKind::Keyword)).collect();
    items.extend(TABLES.iter().map(|(t, c)| CompletionItem::new(*t, CompletionKind::Table).detail(format!("{} colunas", c.len()))));
    items.extend(FUNCTIONS.iter().map(|(name, snippet, sig)| CompletionItem::new(format!("{name}()"), CompletionKind::Function).insert(*snippet).detail(*sig)));
    items.push(CompletionItem::new("select-join", CompletionKind::Snippet).insert("SELECT ${1:*}\nFROM ${2:tabela} t\nJOIN ${3:outra} o ON o.${4:id} = t.${5:id}\n$0").detail("modelo"));
    Some(Completion::new(items))
}

/// Função cujo `(` envolve o cursor e o parâmetro atual (vírgulas no mesmo nível).
fn signature(text: &str, cursor: usize) -> Option<Signature> {
    let mut depth = 0i32;
    let mut commas = 0usize;
    for (i, c) in text[..cursor].char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' if depth > 0 => depth -= 1,
            '(' => {
                let name = text[..i].trim_end().rsplit(|c: char| !c.is_alphanumeric() && c != '_').next()?;
                let (_, _, sig) = FUNCTIONS.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(name))?;
                let open = sig.find('(')? + 1;
                let params: Vec<&str> = sig[open..sig.len() - 1].split(", ").collect();
                let mut at = open;
                for (k, p) in params.iter().enumerate() {
                    if k == commas {
                        return Some(Signature { label: (*sig).into(), active: Some(at..at + p.len()) });
                    }
                    at += p.len() + 2;
                }
                return Some(Signature { label: (*sig).into(), active: None });
            }
            ',' if depth == 0 => commas += 1,
            ';' => return None,
            _ => {}
        }
    }
    None
}

fn hover(text: &str, i: usize) -> Option<HoverInfo> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let start = text[..i].rfind(|c: char| !word(c)).map_or(0, |k| k + 1);
    let end = text[i..].find(|c: char| !word(c)).map_or(text.len(), |k| i + k);
    let w = &text[start..end];
    if let Some(cols) = columns(w) {
        let list: Vec<String> = cols.iter().map(|(c, t)| format!("{c} {t}")).collect();
        return Some(HoverInfo { range: start..end, title: format!("tabela {w}"), detail: list.join(", ") });
    }
    let (_, _, sig) = FUNCTIONS.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(w))?;
    Some(HoverInfo { range: start..end, title: (*sig).into(), detail: "função".into() })
}

/// Tabela depois de FROM/JOIN que não existe no catálogo.
fn diagnostics(text: &str) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut prev = "";
    let mut at = 0;
    for w in text.split_inclusive(|c: char| c.is_whitespace() || c == ';') {
        let word = w.trim_end_matches(|c: char| c.is_whitespace() || c == ';');
        if (prev.eq_ignore_ascii_case("from") || prev.eq_ignore_ascii_case("join")) && !word.is_empty() && columns(word).is_none() {
            out.push(Diagnostic::error(at..at + word.len(), format!("tabela desconhecida: {word}")));
        }
        if !word.is_empty() {
            prev = word;
        }
        at += w.len();
    }
    out
}

/// Formatador de exemplo: palavras-chave em maiúsculas (strings e comentários intactos,
/// pois o léxico os marca com outro tipo).
fn format_sql(text: &str) -> Option<String> {
    let mut tokens = Vec::new();
    Language::sql().highlight(text, &mut tokens);
    let mut out = text.to_owned();
    for t in tokens.iter().filter(|t| t.kind == TokenKind::Keyword) {
        let r = t.start as usize..t.end as usize;
        out.replace_range(r.clone(), &text[r].to_uppercase());
    }
    Some(out)
}

/// Instrução (entre `;`) sob o cursor.
fn statement(text: &str, cursor: usize) -> &str {
    let start = text[..cursor].rfind(';').map_or(0, |i| i + 1);
    let end = text[cursor..].find(';').map_or(text.len(), |i| cursor + i);
    text[start..end].trim()
}

impl View for Demo {
    fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self> {
        let t = cx.theme();
        let (line, col) = self.sql.line_col(self.sql.caret());
        let editor = CodeEditor::new("sql", &self.sql, |d: &mut Demo| &mut d.sql)
            .completion(|_, req| complete(req))
            .signature(|_, text, i| signature(text, i))
            .hover(|_, text, i| hover(text, i))
            .diagnostics(diagnostics(self.sql.text()))
            .formatter(|_, text| format_sql(text))
            .rulers(vec![80])
            .on_key(|d, ev, cx| {
                if !(ev.mods.ctrl && ev.key == Key::Enter) {
                    return false;
                }
                let s = statement(d.sql.text(), d.sql.caret()).replace('\n', " ");
                d.status = format!("executado: {}", s.chars().take(90).collect::<String>());
                cx.notify();
                true
            })
            .render(cx)
            .flex_1()
            .min_h(0.0);
        let next_theme = t.toggled();
        let bar = div()
            .flex_row()
            .items_center()
            .justify_between()
            .h(28.0)
            .px(12.0)
            .text_size(t.typography.xs)
            .text_color(t.muted_foreground)
            .child(text(self.status.clone()))
            .child(
                div()
                    .flex_row()
                    .gap(16.0)
                    .items_center()
                    .child(text(format!("Ln {}, Col {}", line + 1, col + 1)))
                    .child(div().cursor_pointer().child(if t.dark { "Tema claro" } else { "Tema escuro" }).on_click(move |_, _, cx| cx.set_theme(next_theme.clone()))),
            );
        div().size_full().flex_col().p(16.0).gap(8.0).bg(t.background).text_color(t.foreground).child(editor).child(bar)
    }
}

fn main() {
    let mut sql = CodeEditorState::with_text(SAMPLE).language(Language::sql()).placeholder("-- escreva SQL aqui");
    if std::env::var("HGUI_DEMO_OPEN").is_ok_and(|v| v == "1") {
        // Cursor depois de `u.na` na segunda linha, com a lista aberta.
        let at = SAMPLE.find("u.name").expect("amostra") + "u.na".len();
        sql.set_caret(at, false);
        let req = CompletionRequest { text: SAMPLE, cursor: at, word: sql.word_before_caret(), trigger: higanbana_gpui::code::CompletionTrigger::Invoked };
        sql.set_completion(complete(&req));
    }
    let view = Demo { sql, status: "pronto".into() };
    let opts = WindowOptions { title: "higanbana-gpui · editor SQL".into(), size: size(960.0, 600.0), resizable: true, ..Default::default() };
    if let Err(e) = App::new().run(opts, view) {
        eprintln!("erro: {e}");
    }
}
