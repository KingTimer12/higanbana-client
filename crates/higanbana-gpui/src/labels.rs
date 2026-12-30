//! Textos que os componentes desenham por conta própria (botões, estados vazios, menus).
//!
//! O padrão é português ([`Labels::pt`]); [`Labels::en`] traz inglês. O app escolhe uma vez, em
//! `App::labels`, ou troca com [`set`] a qualquer momento. Para mudar só alguns:
//! `Labels { browse: "Escolher…", ..Labels::pt() }`. Onde o componente tem um método próprio
//! (`.empty(..)`, `.confirm_label(..)`), ele vence.
use std::cell::Cell;

/// Conjunto de textos. Os que levam um número ou valor são funções.
#[derive(Clone, Copy, Debug)]
pub struct Labels {
    // Geral
    /// "Carregando…"
    pub loading: &'static str,
    /// "Sem resultados"
    pub no_results: &'static str,
    /// "Nenhum resultado"
    pub nothing_found: &'static str,
    /// "Cancelar"
    pub cancel: &'static str,
    /// "Confirmar"
    pub confirm: &'static str,
    /// "Tem certeza?"
    pub confirm_title: &'static str,
    /// "Não perguntar de novo"
    pub dont_ask_again: &'static str,
    // Formulários
    /// "Procurar…"
    pub browse: &'static str,
    /// "Selecione..."
    pub select: &'static str,
    /// "Buscar..."
    pub search: &'static str,
    /// "••••••••  (salva)"
    pub saved_password: &'static str,
    /// "Nenhum"
    pub shortcut_none: &'static str,
    /// "Pressione o atalho…"
    pub shortcut_prompt: &'static str,
    /// "Chave"
    pub key: &'static str,
    /// "Valor"
    pub value: &'static str,
    /// "Adicionar"
    pub add: &'static str,
    /// "Caps Lock ativado"
    pub caps_lock_on: &'static str,
    // Dados
    /// "Sem dados"
    pub no_data: &'static str,
    /// "Sem linhas"
    pub no_rows: &'static str,
    /// "Vazio"
    pub empty: &'static str,
    /// "Nada encontrado"
    pub no_matches: &'static str,
    /// "Falha ao carregar"
    pub load_failed: &'static str,
    /// "Tentar de novo"
    pub retry: &'static str,
    // Abas
    /// "Buscar abas…"
    pub tabs_search: &'static str,
    /// "Nenhuma aba"
    pub tabs_none: &'static str,
    /// "Fechar"
    pub tab_close: &'static str,
    /// "Fechar outras"
    pub tab_close_others: &'static str,
    /// "Fechar à direita"
    pub tab_close_right: &'static str,
    /// "Fixar"
    pub tab_pin: &'static str,
    /// "Desafixar"
    pub tab_unpin: &'static str,
    /// "Renomear"
    pub tab_rename: &'static str,
    // Busca e editor de código
    /// "Buscar"
    pub find: &'static str,
    /// "Substituir"
    pub replace: &'static str,
    /// "Substituir por"
    pub replace_with: &'static str,
    /// "Substituir tudo"
    pub replace_all: &'static str,
    /// "Ir para linha"
    pub goto_line: &'static str,
    /// "linha[:coluna]"
    pub goto_placeholder: &'static str,
    /// "↵ inserir   ↑↓ escolher   esc fechar"
    pub completion_hint: &'static str,
    /// "Buscar no log"
    pub find_in_log: &'static str,
    /// "Sem registros."
    pub no_logs: &'static str,
    // Plano de execução
    /// "Sem plano. Rode um EXPLAIN."
    pub plan_empty: &'static str,
    /// "Sem plano."
    pub flame_empty: &'static str,
    /// "Operação"
    pub operation: &'static str,
    /// "Custo"
    pub cost: &'static str,
    /// "Tempo"
    pub time: &'static str,
    /// "Linhas"
    pub rows: &'static str,
    /// "Abrir tudo"
    pub expand_nodes: &'static str,
    /// "Fechar tudo"
    pub collapse_nodes: &'static str,
    /// "novo" (nó sem par no plano anterior)
    pub plan_new: &'static str,
    /// "sumiu" (nó que só o plano anterior tem)
    pub plan_removed: &'static str,
    // Diff
    /// "Nada para comparar."
    pub diff_empty: &'static str,
    /// "Sem diferenças."
    pub diff_identical: &'static str,
    /// "Unificado"
    pub diff_unified: &'static str,
    /// "Lado a lado"
    pub diff_split: &'static str,
    /// "Expandir tudo"
    pub diff_expand: &'static str,
    /// "Recolher"
    pub diff_collapse: &'static str,
    // Conversa
    /// "Nenhuma mensagem"
    pub chat_empty: &'static str,
    /// "Escreva uma mensagem…"
    pub chat_placeholder: &'static str,
    /// "Copiar"
    pub copy: &'static str,
    /// "Inserir no editor"
    pub insert: &'static str,
    /// "Enviar"
    pub send: &'static str,
    /// "Parar"
    pub stop: &'static str,
    /// "código"
    pub code: &'static str,
    // Texto rico e vídeo
    /// "Aplicar"
    pub apply: &'static str,
    /// "Editar"
    pub edit: &'static str,
    /// "Sem marca-texto"
    pub no_highlight: &'static str,
    /// "Cor padrão"
    pub default_color: &'static str,
    /// "Nenhum vídeo"
    pub no_video: &'static str,
    /// "Sem áudio"
    pub no_audio: &'static str,
    /// "Sem legenda"
    pub no_subtitles: &'static str,
    // Com valor
    /// `Carregar mais ({n})`
    pub load_more: fn(usize) -> String,
    /// `{n} encontrados`
    pub found: fn(usize) -> String,
    /// `{atual} de {n}`
    pub found_at: fn(usize, usize) -> String,
    /// `1 a {n}`
    pub line_range: fn(usize) -> String,
    /// `{n} linhas iguais (clique para expandir)`
    pub equal_lines: fn(usize) -> String,
    /// `{n} linhas iguais` (sem o convite ao clique)
    pub equal_lines_fixed: fn(usize) -> String,
    /// `custo total {n}`
    pub total_cost: fn(&str) -> String,
    /// "era Seq Scan em pedidos" (o passo que estava no lugar)
    pub plan_was: fn(&str) -> String,
    /// `tempo total {n}`
    pub total_time: fn(&str) -> String,
    /// `{n} {}`
    pub words: fn(usize) -> String,
    /// `{n} caracteres`
    pub chars: fn(usize) -> String,
}

static PT: Labels = Labels::pt();

impl Labels {
    /// Português (o padrão).
    pub const fn pt() -> Self {
        Self {
            loading: "Carregando…",
            no_results: "Sem resultados",
            nothing_found: "Nenhum resultado",
            cancel: "Cancelar",
            confirm: "Confirmar",
            confirm_title: "Tem certeza?",
            dont_ask_again: "Não perguntar de novo",
            browse: "Procurar…",
            select: "Selecione...",
            search: "Buscar...",
            saved_password: crate::components::SAVED_PLACEHOLDER,
            shortcut_none: "Nenhum",
            shortcut_prompt: "Pressione o atalho…",
            key: "Chave",
            value: "Valor",
            add: "Adicionar",
            caps_lock_on: "Caps Lock ativado",
            no_data: "Sem dados",
            no_rows: "Sem linhas",
            empty: "Vazio",
            no_matches: "Nada encontrado",
            load_failed: "Falha ao carregar",
            retry: "Tentar de novo",
            tabs_search: "Buscar abas…",
            tabs_none: "Nenhuma aba",
            tab_close: "Fechar",
            tab_close_others: "Fechar outras",
            tab_close_right: "Fechar à direita",
            tab_pin: "Fixar",
            tab_unpin: "Desafixar",
            tab_rename: "Renomear",
            find: "Buscar",
            replace: "Substituir",
            replace_with: "Substituir por",
            replace_all: "Substituir tudo",
            goto_line: "Ir para linha",
            goto_placeholder: "linha[:coluna]",
            completion_hint: "↵ inserir   ↑↓ escolher   esc fechar",
            find_in_log: "Buscar no log",
            no_logs: "Sem registros.",
            plan_empty: "Sem plano. Rode um EXPLAIN.",
            flame_empty: "Sem plano.",
            operation: "Operação",
            cost: "Custo",
            time: "Tempo",
            rows: "Linhas",
            expand_nodes: "Abrir tudo",
            collapse_nodes: "Fechar tudo",
            plan_new: "novo",
            plan_removed: "sumiu",
            diff_empty: "Nada para comparar.",
            diff_identical: "Sem diferenças.",
            diff_unified: "Unificado",
            diff_split: "Lado a lado",
            diff_expand: "Expandir tudo",
            diff_collapse: "Recolher",
            chat_empty: "Nenhuma mensagem",
            chat_placeholder: "Escreva uma mensagem…",
            copy: "Copiar",
            insert: "Inserir no editor",
            send: "Enviar",
            stop: "Parar",
            code: "código",
            apply: "Aplicar",
            edit: "Editar",
            no_highlight: "Sem marca-texto",
            default_color: "Cor padrão",
            no_video: "Nenhum vídeo",
            no_audio: "Sem áudio",
            no_subtitles: "Sem legenda",
            load_more: |n| format!("Carregar mais ({n})"),
            found: |n| format!("{n} encontrados"),
            found_at: |c, n| format!("{c} de {n}"),
            line_range: |n| format!("1 a {n}"),
            equal_lines: |n| format!("{n} linhas iguais (clique para expandir)"),
            equal_lines_fixed: |n| format!("{n} linhas iguais"),
            total_cost: |n| format!("custo total {n}"),
            plan_was: |s| format!("era {s}"),
            total_time: |n| format!("tempo total {n}"),
            words: |n| format!("{n} {}", if n == 1 { "palavra" } else { "palavras" }),
            chars: |n| format!("{n} caracteres"),
        }
    }

    /// Inglês.
    pub const fn en() -> Self {
        Self {
            loading: "Loading…",
            no_results: "No results",
            nothing_found: "No results",
            cancel: "Cancel",
            confirm: "Confirm",
            confirm_title: "Are you sure?",
            dont_ask_again: "Don't ask again",
            browse: "Browse…",
            select: "Select...",
            search: "Search...",
            saved_password: "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}  (saved)",
            shortcut_none: "None",
            shortcut_prompt: "Press the shortcut…",
            key: "Key",
            value: "Value",
            add: "Add",
            caps_lock_on: "Caps Lock is on",
            no_data: "No data",
            no_rows: "No rows",
            empty: "Empty",
            no_matches: "Nothing found",
            load_failed: "Failed to load",
            retry: "Try again",
            tabs_search: "Search tabs…",
            tabs_none: "No tabs",
            tab_close: "Close",
            tab_close_others: "Close others",
            tab_close_right: "Close to the right",
            tab_pin: "Pin",
            tab_unpin: "Unpin",
            tab_rename: "Rename",
            find: "Find",
            replace: "Replace",
            replace_with: "Replace with",
            replace_all: "Replace all",
            goto_line: "Go to line",
            goto_placeholder: "line[:column]",
            completion_hint: "↵ insert   ↑↓ choose   esc close",
            find_in_log: "Find in log",
            no_logs: "No entries.",
            plan_empty: "No plan. Run an EXPLAIN.",
            flame_empty: "No plan.",
            operation: "Operation",
            cost: "Cost",
            time: "Time",
            rows: "Rows",
            expand_nodes: "Expand all",
            collapse_nodes: "Collapse all",
            plan_new: "new",
            plan_removed: "removed",
            diff_empty: "Nothing to compare.",
            diff_identical: "No differences.",
            diff_unified: "Unified",
            diff_split: "Side by side",
            diff_expand: "Expand all",
            diff_collapse: "Collapse",
            chat_empty: "No messages",
            chat_placeholder: "Write a message…",
            copy: "Copy",
            insert: "Insert into editor",
            send: "Send",
            stop: "Stop",
            code: "code",
            apply: "Apply",
            edit: "Edit",
            no_highlight: "No highlight",
            default_color: "Default color",
            no_video: "No video",
            no_audio: "No audio",
            no_subtitles: "No subtitles",
            load_more: |n| format!("Load more ({n})"),
            found: |n| format!("{n} found"),
            found_at: |c, n| format!("{c} of {n}"),
            line_range: |n| format!("1 to {n}"),
            equal_lines: |n| format!("{n} equal lines (click to expand)"),
            equal_lines_fixed: |n| format!("{n} equal lines"),
            total_cost: |n| format!("total cost {n}"),
            plan_was: |s| format!("was {s}"),
            total_time: |n| format!("total time {n}"),
            words: |n| format!("{n} {}", if n == 1 { "word" } else { "words" }),
            chars: |n| format!("{n} characters"),
        }
    }
}

impl Default for Labels {
    fn default() -> Self {
        Self::pt()
    }
}

thread_local! {
    // Por thread, como a UI: os testes que trocam o idioma não afetam os vizinhos.
    static CURRENT: Cell<&'static Labels> = const { Cell::new(&PT) };
}

/// Troca os textos da thread da UI. Vale a partir do próximo render; textos já guardados num
/// estado (ex.: o placeholder de um `ChatState`) ficam como foram criados. O conjunto vive até
/// o fim do processo, então é para trocar de idioma, não para chamar a cada quadro.
pub fn set(labels: Labels) {
    CURRENT.set(Box::leak(Box::new(labels)));
}

/// Os textos em uso.
pub fn labels() -> &'static Labels {
    CURRENT.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padrao_portugues_e_troca() {
        assert_eq!(labels().browse, "Procurar…");
        set(Labels { browse: "Pick…", ..Labels::en() });
        assert_eq!((labels().browse, labels().send), ("Pick…", "Send"));
        assert_eq!((labels().words)(1), "1 word");
        assert_eq!((labels().select, labels().search), ("Select...", "Search..."));
        assert_eq!((labels().equal_lines)(3), "3 equal lines (click to expand)");
        set(Labels::pt());
        assert_eq!((labels().words)(2), "2 palavras");
    }
}
