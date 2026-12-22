//! Peças das telas secundárias (F4): IconButton, EmptyState, Welcome, ShortcutRecorder, LogView, DiffView, TreeTable e ChatPanel.
use super::{preview, row};
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

/// Estado das demos desta página.
#[derive(Default)]
pub struct ScreensDemo {
    pub tips: [TooltipState; 4],
    pub bold: bool,
    pub italic: bool,
    pub clicks: u32,
    pub rec: ShortcutRecorderState,
    pub rec_note: String,
    pub log: LogState,
    pub log_empty: LogState,
    pub log_live: bool,
    pub log_seq: u64,
    pub diff: DiffDemo,
    pub plan: PlanDemo,
    pub chat: ChatDemo,
}

fn tip(i: usize) -> impl Fn(&mut Gallery) -> &mut TooltipState {
    move |v: &mut Gallery| &mut v.screens.tips[i]
}

pub fn icon_button(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.screens;
    let refresh = IconButton::new("ib-atualizar", "refresh-cw")
        .tooltip(&d.tips[0], tip(0), "Atualizar")
        .shortcut("f5")
        .on_click(|v: &mut Gallery, _, cx| {
            v.screens.clicks += 1;
            cx.notify();
        })
        .render(cx);
    let save = IconButton::new("ib-salvar", "download").variant(Variant::Outline).tooltip(&d.tips[1], tip(1), "Salvar").shortcut("ctrl-s").render(cx);
    let off = IconButton::new("ib-off", "x").disabled(true).render(cx);
    let ghost = row().child(refresh).child(save).child(off).child(text(format!("Cliques: {}", d.clicks)));
    let bold = IconButton::new("ib-negrito", "bold")
        .toggle(d.bold)
        .on_toggle(|v: &mut Gallery, on, cx| {
            v.screens.bold = on;
            cx.notify();
        })
        .tooltip(&d.tips[2], tip(2), "Negrito")
        .shortcut("ctrl-b")
        .render(cx);
    let italic = IconButton::new("ib-italico", "italic")
        .toggle(d.italic)
        .on_toggle(|v: &mut Gallery, on, cx| {
            v.screens.italic = on;
            cx.notify();
        })
        .tooltip(&d.tips[3], tip(3), "Itálico")
        .shortcut("ctrl-i")
        .render(cx);
    vec![preview(cx, "Ghost, outline e desabilitado", ghost), preview(cx, "Toggle", row().child(bold).child(italic))]
}

pub fn empty_state(_: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let create = Button::new("es-criar", "Nova conexão").icon(icon("plus")).render(cx);
    let empty = EmptyState::new("Nenhuma conexão").icon("inbox").description("Crie uma conexão para começar a explorar seus dados.").action(create).render(cx);
    let welcome = Welcome::new("es-welcome", "Bem-vindo")
        .subtitle("Comece por uma destas ações.")
        .card(WelcomeCard::new("plus", "Nova conexão").description("Conecte a um banco local ou remoto."))
        .card(WelcomeCard::new("folder-open", "Abrir projeto").description("Retome de onde parou."))
        .card(WelcomeCard::new("book-open", "Documentação").description("Guias e referência."))
        .card(WelcomeCard::new("settings-2", "Preferências").description("Tema, atalhos e editor."))
        .render(cx);
    vec![preview(cx, "EmptyState", empty), preview(cx, "Welcome (cards escalonados, sobem no hover)", welcome)]
}

pub fn shortcut_recorder(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.screens;
    let taken = ["ctrl-s", "ctrl-k"].into_iter().filter_map(|s| higanbana_gpui::Keystroke::parse(s).ok());
    let rec = ShortcutRecorder::new("sr", &d.rec, |v: &mut Gallery| &mut v.screens.rec)
        .taken(taken)
        .on_change(|v: &mut Gallery, ks, cx| {
            v.screens.rec_note = ks.map_or_else(|| "Atalho apagado.".into(), |k| format!("Gravado: {}", k.display()));
            cx.notify();
        })
        .on_conflict(|v: &mut Gallery, ks, _, cx| {
            v.screens.rec_note = format!("{} já está em uso.", ks.display());
            cx.notify();
        })
        .render(cx);
    let note = text(if d.rec_note.is_empty() { "Clique e pressione uma combinação; Ctrl+S e Ctrl+K estão ocupados.".to_owned() } else { d.rec_note.clone() })
        .text_size(cx.theme().typography.sm)
        .text_color(cx.theme().muted_foreground);
    vec![preview(cx, "Gravar atalho (Backspace limpa, Escape cancela)", div().flex_col().gap(12.0).items_center().child(row().child(rec)).child(note))]
}

/// Linha falsa de log, variando o nível pelo número.
fn fake_line(v: &mut Gallery) {
    let n = v.screens.log_seq;
    v.screens.log_seq += 1;
    let (level, msg) = match n % 11 {
        3 => (LogLevel::Warn, format!("[{n:05}] requisição lenta: 812 ms em /api/itens")),
        7 => (LogLevel::Error, format!("[{n:05}] falha ao conectar em 10.0.0.4:5432 (tentativa {})", n % 5 + 1)),
        5 | 9 => (LogLevel::Debug, format!("[{n:05}] cache: {} entradas, {} expiradas", 100 + n % 37, n % 7)),
        1 => (LogLevel::Trace, format!("[{n:05}] poll → nada novo")),
        _ => (LogLevel::Info, format!("[{n:05}] GET /api/itens 200 ({} ms)", 3 + n % 40)),
    };
    v.screens.log.push(level, &msg);
}

fn tick(v: &mut Gallery, cx: &mut EventCx) {
    if !v.screens.log_live {
        return;
    }
    fake_line(v);
    cx.spawn_timer(std::time::Duration::from_millis(250), tick);
    cx.notify();
}

pub fn log_view(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.screens;
    let btn = |id: &'static str, label: &'static str| Button::new(id, label).size(ComponentSize::Compact).variant(Variant::Outline);
    let live = Button::new("log-live", if d.log_live { "Pausar" } else { "Ao vivo" })
        .size(ComponentSize::Compact)
        .variant(if d.log_live { Variant::Secondary } else { Variant::Outline })
        .on_click(|v: &mut Gallery, _, cx| {
            v.screens.log_live ^= true;
            tick(v, cx);
            cx.notify();
        })
        .render(cx);
    let one = btn("log-one", "+1 linha")
        .on_click(|v: &mut Gallery, _, cx| {
            fake_line(v);
            cx.notify();
        })
        .render(cx);
    let many = btn("log-many", "+10 000 linhas")
        .on_click(|v: &mut Gallery, _, cx| {
            for _ in 0..10_000 {
                fake_line(v);
            }
            cx.notify();
        })
        .render(cx);
    let multi = btn("log-multi", "Pilha (várias linhas)")
        .on_click(|v: &mut Gallery, _, cx| {
            v.screens.log.push(LogLevel::Error, "panic: índice fora do limite\n  em itens::buscar (src/itens.rs:42)\n  em api::get (src/api.rs:17)\n");
            cx.notify();
        })
        .render(cx);
    let clear = btn("log-clear", "Limpar")
        .on_click(|v: &mut Gallery, _, cx| {
            v.screens.log.clear();
            cx.notify();
        })
        .render(cx);
    let t = cx.theme();
    let frame = |body: Element<Gallery>| div().w(680.0).h(320.0).flex_col().rounded(t.radius).border(1.0, t.border).overflow_hidden().child(body);
    let log = LogView::new("log-demo", &d.log, |v: &mut Gallery| &mut v.screens.log).empty("Sem registros. Use os botões acima.").render(cx);
    let hint = text(format!("{} linhas. Clique seleciona (Shift estende); Cmd/Ctrl+C copia, Cmd/Ctrl+A tudo, Cmd/Ctrl+F busca.", d.log.len()))
        .text_size(t.typography.sm)
        .text_color(t.muted_foreground);
    let empty = LogView::new("log-vazio", &d.log_empty, |v: &mut Gallery| &mut v.screens.log_empty).render(cx);
    vec![
        preview(
            cx,
            "Log que cresce (segue o fim; role para cima e aparece \"↓ ir ao fim\")",
            div().flex_col().gap(12.0).items_center().child(row().child(live).child(one).child(many).child(multi).child(clear)).child(frame(log)).child(hint),
        ),
        preview(cx, "Vazio", frame(empty)),
    ]
}

/// Estado da demo do DiffView: exemplo, vazio e sem diferenças.
pub struct DiffDemo {
    pub main: DiffState,
    pub empty: DiffState,
    pub same: DiffState,
}

const DIFF_OLD: &str = "-- relatório mensal
SELECT c.id, c.nome, sum(p.total) AS total
FROM clientes c
JOIN pedidos p ON p.cliente_id = c.id
WHERE p.criado_em >= :inicio
  AND p.status = 'pago'
GROUP BY c.id, c.nome
ORDER BY total DESC
LIMIT 50;

-- auxiliares
SELECT count(*) FROM clientes;
SELECT count(*) FROM pedidos;
SELECT count(*) FROM itens;
SELECT count(*) FROM pagamentos;
SELECT count(*) FROM entregas;
SELECT count(*) FROM devolucoes;
SELECT max(criado_em) FROM pedidos;
SELECT min(criado_em) FROM pedidos;";

const DIFF_NEW: &str = "-- relatório mensal (por região)
SELECT c.id, c.nome, c.regiao, sum(p.total) AS total
FROM clientes c
JOIN pedidos p ON p.cliente_id = c.id
WHERE p.criado_em >= :inicio
  AND p.criado_em < :fim
  AND p.status IN ('pago', 'enviado')
GROUP BY c.id, c.nome, c.regiao
ORDER BY total DESC
LIMIT 100;

-- auxiliares
SELECT count(*) FROM clientes;
SELECT count(*) FROM pedidos;
SELECT count(*) FROM itens;
SELECT count(*) FROM pagamentos;
SELECT count(*) FROM entregas;
SELECT count(*) FROM devolucoes;
SELECT max(criado_em) FROM pedidos;";

impl Default for DiffDemo {
    fn default() -> Self {
        Self { main: DiffState::new(DIFF_OLD, DIFF_NEW), empty: DiffState::default(), same: DiffState::new("SELECT 1;", "SELECT 1;") }
    }
}

/// Dois arquivos de `n` linhas com uma mudança a cada ~400.
fn big_texts(n: usize) -> (String, String) {
    let old: Vec<String> = (0..n).map(|i| format!("INSERT INTO itens (id, nome, preco) VALUES ({i}, 'item {i}', {}.{:02});", i % 90 + 1, i % 100)).collect();
    let mut new = old.clone();
    for i in (0..n).step_by(397) {
        new[i] = format!("UPDATE itens SET preco = preco * 1.1 WHERE id = {i};");
    }
    (old.join("\n"), new.join("\n"))
}

pub fn diff_view(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let t = cx.theme();
    let d = &v.screens.diff;
    let btn = |id: &'static str, label: &'static str| Button::new(id, label).size(ComponentSize::Compact).variant(Variant::Outline);
    let sample = btn("diff-sample", "Exemplo").on_click(|v: &mut Gallery, _, cx| {
        v.screens.diff.main.set_texts(DIFF_OLD, DIFF_NEW);
        cx.notify();
    });
    let big = btn("diff-big", "Arquivo grande (20 000 linhas)").on_click(|v: &mut Gallery, _, cx| {
        let (a, b) = big_texts(20_000);
        v.screens.diff.main.set_texts(&a, &b);
        cx.notify();
    });
    let swap = btn("diff-mode", "Alternar modo").on_click(|v: &mut Gallery, _, cx| {
        v.screens.diff.main.toggle_mode();
        cx.notify();
    });
    let (sample, big, swap) = (sample.render(cx), big.render(cx), swap.render(cx));
    let frame = |body: Element<Gallery>, h: f32| div().w(760.0).h(h).flex_col().rounded(t.radius).border(1.0, t.border).overflow_hidden().child(body);
    let main = DiffView::new("diff-demo", &d.main, |v: &mut Gallery| &mut v.screens.diff.main).language(higanbana_gpui::code::Language::sql()).render(cx);
    let empty = DiffView::new("diff-vazio", &d.empty, |v: &mut Gallery| &mut v.screens.diff.empty).render(cx);
    let same = DiffView::new("diff-igual", &d.same, |v: &mut Gallery| &mut v.screens.diff.same).render(cx);
    vec![
        preview(
            cx,
            "Unificado ou lado a lado; palavras mudadas destacadas; \"⋯\" expande os trechos iguais",
            div().flex_col().gap(12.0).items_center().child(row().child(sample).child(big).child(swap)).child(frame(main, 380.0)),
        ),
        preview(cx, "Sem diferenças", frame(same, 120.0)),
        preview(cx, "Vazio", frame(empty, 120.0)),
    ]
}

/// Estado da demo do TreeTable: plano, comparação e vazio.
pub struct PlanDemo {
    pub main: PlanState,
    pub cmp: PlanState,
    pub empty: PlanState,
}

/// Plano de exemplo; `tuned` = depois de criar o índice em `pedidos.cliente_id`.
fn sample_plan(tuned: bool) -> PlanNode {
    let orders = if tuned {
        PlanNode::new("Index Scan", 310.0, 4.1, 1840).detail("pedidos_cliente_idx on pedidos p")
    } else {
        PlanNode::new("Seq Scan", 1890.0, 38.6, 1840).detail("pedidos p").detail_lines(["Filter: status = 'pago'", "Rows Removed by Filter: 48 160"]).badge(PlanBadge::warning("Tabela inteira").hint("falta um índice"))
    };
    let join_cost = if tuned { 520.0 } else { 2140.0 };
    let join_ms = if tuned { 9.8 } else { 47.2 };
    PlanNode::new("Limit", join_cost + 95.0, join_ms + 3.1, 50).child(
        PlanNode::new("Sort", join_cost + 90.0, join_ms + 2.9, 50).detail("Sort Key: total DESC").child(
            PlanNode::new("HashAggregate", join_cost + 60.0, join_ms + 1.8, 412).detail("Group Key: c.id").child(
                PlanNode::new("Hash Join", join_cost, join_ms, 1840)
                    .detail("Hash Cond: p.cliente_id = c.id")
                    .child(orders)
                    .child(PlanNode::new("Hash", 180.0, 3.4, 5000).child(PlanNode::new("Seq Scan", 150.0, 2.7, 5000).detail("clientes c"))),
            ),
        ),
    )
}

/// Plano largo para ver a virtualização: `n` ramos de Append com dois níveis cada.
fn big_plan(n: usize) -> PlanNode {
    let mut root = PlanNode::new("Append", None, None, None).detail(format!("{n} partições"));
    let (mut cost, mut time) = (0.0, 0.0);
    for i in 0..n {
        let c = 10.0 + (i % 37) as f64 * 3.0;
        let ms = 0.2 + (i % 11) as f64 * 0.15;
        cost += c;
        time += ms;
        root = root.child(PlanNode::new("Bitmap Heap Scan", c, ms, 100).detail(format!("eventos_p{i}")).child(PlanNode::new("Bitmap Index Scan", c * 0.3, ms * 0.4, 100)));
    }
    root.cost = Some(cost);
    root.time_ms = Some(time);
    root
}

impl Default for PlanDemo {
    fn default() -> Self {
        Self { main: PlanState::new(sample_plan(false)), cmp: PlanState::new(sample_plan(true)).with_baseline(sample_plan(false)), empty: PlanState::default() }
    }
}

pub fn tree_table(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let t = cx.theme();
    let d = &v.screens.plan;
    let btn = |id: &'static str, label: &'static str| Button::new(id, label).size(ComponentSize::Compact).variant(Variant::Outline);
    let sample = btn("plan-sample", "Exemplo").on_click(|v: &mut Gallery, _, cx| {
        v.screens.plan.main.set_plan(Some(sample_plan(false)));
        cx.notify();
    });
    let big = btn("plan-big", "Plano grande (6 000 nós)").on_click(|v: &mut Gallery, _, cx| {
        v.screens.plan.main.set_plan(Some(big_plan(3000)));
        cx.notify();
    });
    let (sample, big) = (sample.render(cx), big.render(cx));
    let frame = |body: Element<Gallery>, h: f32| div().w(860.0).h(h).flex_col().rounded(t.radius).border(1.0, t.border).overflow_hidden().child(body);
    let main = TreeTable::new("plan-demo", &d.main, |v: &mut Gallery| &mut v.screens.plan.main).heatmap(true).render(cx);
    let flame = FlameGraph::new("plan-flame", &d.main).tooltip(true).render(cx);
    let cmp = TreeTable::new("plan-cmp", &d.cmp, |v: &mut Gallery| &mut v.screens.plan.cmp).all_deltas(true).render(cx);
    let cmp_flame = FlameGraph::new("plan-cmp-flame", &d.cmp).render(cx);
    let empty = TreeTable::new("plan-vazio", &d.empty, |v: &mut Gallery| &mut v.screens.plan.empty).render(cx);
    let flame_frame = |body: Element<Gallery>| div().w(860.0).p(4.0).rounded(t.radius).border(1.0, t.border).child(body);
    vec![
        preview(
            cx,
            "Plano em árvore com barras de custo e tempo; o gargalo (maior valor próprio) em destaque",
            div().flex_col().gap(12.0).items_center().child(row().child(sample).child(big)).child(frame(main, 300.0)),
        ),
        preview(cx, "Flame graph (largura = total na métrica; cor = valor próprio)", flame_frame(flame)),
        preview(cx, "Comparação com o plano anterior (índice novo): Δ verde melhorou, vermelho piorou; o que foi trocado diz o que era e o que sumiu fica apagado", div().flex_col().gap(12.0).child(frame(cmp, 240.0)).child(flame_frame(cmp_flame))),
        preview(cx, "Vazio", frame(empty, 120.0)),
    ]
}

/// Estado da demo do ChatPanel: conversa com exemplo, streaming simulado e vazia.
pub struct ChatDemo {
    pub main: ChatState,
    pub empty: ChatState,
    /// Resposta sendo "digitada" e quanto já saiu (em caracteres).
    pub reply: &'static str,
    pub sent: usize,
    pub note: String,
}

const CHAT_REPLY: &str = "Claro! Para listar os pedidos mais recentes de cada cliente, use uma *window function*:\n\n```sql\nSELECT cliente_id, pedido_id, criado_em\nFROM (\n  SELECT p.*, row_number() OVER (PARTITION BY cliente_id ORDER BY criado_em DESC) AS n\n  FROM pedidos p\n) t\nWHERE n = 1;\n```\n\nPontos importantes:\n\n- `row_number()` numera as linhas **por cliente**;\n- um índice em `(cliente_id, criado_em DESC)` deixa a consulta bem mais rápida.";

impl Default for ChatDemo {
    fn default() -> Self {
        let mut main = ChatState::new();
        main.push(ChatRole::User, "Como conto as linhas de uma tabela grande sem travar o banco?");
        main.push(
            ChatRole::Assistant,
            "Um `count(*)` exato varre a tabela inteira. Se uma **estimativa** basta, leia as estatísticas:\n\n```sql\nSELECT reltuples::bigint AS estimativa\nFROM pg_class\nWHERE relname = 'pedidos';\n```\n\nO valor é atualizado pelo `ANALYZE` e pelo autovacuum.",
        );
        main.push(ChatRole::User, "E se eu precisar do número exato?");
        main.push(ChatRole::Assistant, "Aí não tem atalho: rode o `count(*)` numa réplica de leitura ou fora do horário de pico.");
        Self { main, empty: ChatState::new(), reply: CHAT_REPLY, sent: 0, note: String::new() }
    }
}

/// Começa uma resposta simulada e agenda os pedaços.
fn chat_reply(v: &mut Gallery, cx: &mut EventCx) {
    let d = &mut v.screens.chat;
    if d.main.is_streaming() {
        return;
    }
    d.main.start_stream();
    d.sent = 0;
    // Primeiro pedaço depois de uma pausa: mostra os três pontos.
    cx.spawn_timer(std::time::Duration::from_millis(900), chat_tick);
    cx.notify();
}

fn chat_tick(v: &mut Gallery, cx: &mut EventCx) {
    let d = &mut v.screens.chat;
    if !d.main.is_streaming() {
        return;
    }
    let rest = &d.reply[d.sent..];
    let n = rest.char_indices().nth(6).map_or(rest.len(), |(i, _)| i);
    d.main.append(&rest[..n]);
    d.sent += n;
    if d.sent >= d.reply.len() {
        d.main.finish_stream();
    } else {
        cx.spawn_timer(std::time::Duration::from_millis(30), chat_tick);
    }
    cx.notify();
}

pub fn chat(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let t = cx.theme();
    let d = &v.screens.chat;
    let stream = Button::new("chat-stream", "Simular resposta")
        .size(ComponentSize::Compact)
        .variant(Variant::Outline)
        .disabled(d.main.is_streaming())
        .on_click(|v: &mut Gallery, _, cx| {
            v.screens.chat.main.push(ChatRole::User, "Como pego o pedido mais recente de cada cliente?");
            chat_reply(v, cx);
        })
        .render(cx);
    let clear = Button::new("chat-clear", "Limpar")
        .size(ComponentSize::Compact)
        .variant(Variant::Outline)
        .on_click(|v: &mut Gallery, _, cx| {
            v.screens.chat.main.clear();
            cx.notify();
        })
        .render(cx);
    let main = ChatPanel::new("chat-demo", &d.main, |v: &mut Gallery| &mut v.screens.chat.main)
        .empty("Comece uma conversa", "Pergunte sobre SQL, esquemas ou planos de execução.")
        .on_send(|v: &mut Gallery, _, cx| chat_reply(v, cx))
        .on_insert(|v: &mut Gallery, code, cx| {
            v.screens.chat.note = format!("Inserido no editor: {} linha(s).", code.lines().count());
            cx.notify();
        })
        .on_stop(|v: &mut Gallery, cx| {
            v.screens.chat.main.finish_stream();
            cx.notify();
        })
        .render(cx);
    let empty = ChatPanel::new("chat-vazio", &d.empty, |v: &mut Gallery| &mut v.screens.chat.empty)
        .empty("Nenhuma mensagem", "Escreva abaixo; Enter envia e Shift+Enter quebra a linha.")
        .render(cx);
    let frame = |body: Element<Gallery>, h: f32| div().w(680.0).h(h).flex_col().rounded(t.radius).border(1.0, t.border).overflow_hidden().child(body);
    let note = text(if d.note.is_empty() { "Enter envia; Shift+Enter quebra a linha. Role para cima durante a resposta para parar de seguir o fim.".to_owned() } else { d.note.clone() })
        .text_size(t.typography.sm)
        .text_color(t.muted_foreground);
    vec![
        preview(
            cx,
            "Conversa com markdown e blocos de código (Copiar, Inserir no editor); streaming simulado por timer",
            div().flex_col().gap(12.0).items_center().child(row().child(stream).child(clear)).child(frame(main, 460.0)).child(note),
        ),
        preview(cx, "Vazio", frame(empty, 260.0)),
    ]
}
