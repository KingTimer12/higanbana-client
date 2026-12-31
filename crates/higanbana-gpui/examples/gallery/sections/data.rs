//! Seções do grupo Dados: a DataGrid (dados, vazia, carregando) e a TreeView (normal,
//! filtrada, linhas de carregando/erro/carregar mais, vazia).
use super::preview;
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;
use std::collections::HashMap;

const ROWS: usize = 10_000;
const NAMES: [&str; 6] = ["Frieren", "Himmel", "Fern", "Stark", "Heiter", "Eisen"];

fn columns() -> Vec<GridColumn> {
    vec![
        GridColumn::new("id").numeric().width(104.0).detail("int4").icon("key-round"),
        GridColumn::new("nome").detail("text"),
        GridColumn::new("idade").numeric().detail("int2"),
        GridColumn::new("ativo"),
        GridColumn::new("perfil"),
        GridColumn::new("observação").width(260.0),
    ]
}

/// Texto cru da célula (com a edição por cima).
fn raw(v: &Gallery, (r, c): (usize, usize)) -> Option<String> {
    if let Some(s) = v.grid_edits.get(&(r, c)) {
        return Some(s.clone());
    }
    Some(match c {
        0 => (r + 1).to_string(),
        1 => NAMES[r % NAMES.len()].to_owned(),
        2 => (17 + r % 900).to_string(),
        3 => (r % 3 != 0).to_string(),
        4 => format!("/perfil/{}", r + 1),
        _ if r % 9 == 0 => return None,
        _ if r % 9 == 1 => format!("duas linhas\nna observação {r}"),
        _ => format!("Uma observação longa o bastante para ser cortada, linha {r}"),
    })
}

fn content(v: &Gallery, r: usize, c: usize) -> CellContent<Gallery> {
    match (c, raw(v, (r, c))) {
        (_, None) => CellContent::Null,
        (3, Some(s)) => CellContent::Bool(s == "true"),
        (4, Some(s)) => CellContent::Link(s.into()),
        (_, Some(s)) => CellContent::text(s),
    }
}

fn frame(cx: &RenderCx<'_, Gallery>, body: Element<Gallery>, h: f32) -> Element<Gallery> {
    let t = cx.theme();
    div().w(760.0).h(h).rounded(t.radius).border(1.0, t.border).overflow_hidden().child(body)
}

pub fn data_grid(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let t = cx.theme();
    let mut grid = DataGrid::new("dg", &v.grid, |v: &mut Gallery| &mut v.grid, columns(), ROWS, |r, c| content(v, r, c))
        .row_style(|r| match r % 11 {
            3 => RowStyle::Inserted,
            7 => RowStyle::Deleted,
            _ => RowStyle::Normal,
        })
        .cell_style(|r, c| if v.grid_edits.contains_key(&(r, c)) { CellStyle::Edited } else { CellStyle::Normal })
        .cell_text(raw)
        .editable(|_, (_, c)| matches!(c, 1 | 2 | 5))
        .on_edit(|v: &mut Gallery, cell, s, _| {
            v.grid_note = format!("Editou {cell:?}: {s}");
            v.grid_edits.insert(cell, s);
        })
        .on_sort(|v: &mut Gallery, s, _| v.grid_note = format!("Ordenar por {s:?}"))
        .on_copy(|v: &mut Gallery, sel, cx| {
            // TSV como texto e tabela, mais o HTML: o Excel/Numbers cola com células.
            let text = sel.to_delimited('\t', None, |c| raw(v, c));
            let html = grid_html(sel, None, |c| raw(v, c));
            cx.clipboard_write(&higanbana_gpui::ClipboardItem::text(text.clone()).tsv(text).html(html));
            v.grid_note = format!("Copiou {} células", sel.len());
        })
        .on_follow(|v: &mut Gallery, (r, _), cx| {
            // Abre uma linha extra sob a do link; o mesmo link fecha.
            v.grid_open = (v.grid_open != Some(r)).then_some(r);
            cx.notify();
        })
        .on_copy_advanced(|v: &mut Gallery, sel, _| v.grid_note = format!("Cópia avançada de {} células", sel.len()))
        .cell_tooltip(|r, c| (c == 3).then(|| format!("linha {} está {}", r + 1, if r % 3 != 0 { "ativa" } else { "inativa" }).into()))
        .on_menu(|v: &mut Gallery, at, sel, _, _| v.grid_note = format!("Menu em {at:?} com {} células escolhidas", sel.len()));
    if let Some(r) = v.grid_open {
        let card = div().size_full().flex_col().gap(6.0).p(12.0).bg(t.muted.alpha(0.4)).child(text(format!("Perfil {}", r + 1)).font_weight(600)).child(text(raw(v, (r, 1)).unwrap_or_default()).text_color(t.muted_foreground));
        grid = grid.detail(r, 96.0, card);
    }
    let grid = grid.render(cx);
    let note = if v.grid_note.is_empty() { "Duplo clique, Enter ou F2 editam nome, idade e observação. ⌘/Ctrl+clique no link abre uma linha extra.".to_owned() } else { v.grid_note.clone() };
    let empty = DataGrid::new("dg-vazia", &v.grid_empty, |v: &mut Gallery| &mut v.grid_empty, columns(), 0, |_, _| CellContent::Null).render(cx);
    let loading = DataGrid::new("dg-carregando", &v.grid_loading, |v: &mut Gallery| &mut v.grid_loading, columns(), 3, |r, c| content(v, r, c)).loading(true).render(cx);
    let muted = t.muted_foreground;
    vec![
        preview(cx, "10 mil linhas, tons de linha e edição", div().flex_col().gap(8.0).child(frame(cx, grid, 360.0)).child(text(note).text_size(12.0).text_color(muted))),
        preview(cx, "Vazia", frame(cx, empty, 160.0)),
        preview(cx, "Carregando", frame(cx, loading, 220.0)),
    ]
}

// ---- TreeView ----

const CONNS: [&str; 3] = ["produção", "homologação", "local"];
const SCHEMAS: [&str; 3] = ["public", "auth", "billing"];
const TABLES: [&str; 8] = ["users", "orders", "order_items", "invoices", "sessions", "tokens", "audit_log", "products"];

/// Árvore de exemplo: conexões → schemas → tabelas, e o estado das quatro demos.
pub struct TreeDemo {
    roots: Vec<NodeId>,
    kids: HashMap<NodeId, Vec<NodeId>>,
    names: HashMap<NodeId, String>,
    status: HashMap<NodeId, NodeStatus>,
    generation: u64,
    pub normal: TreeState,
    pub filtered: TreeState,
    pub states: TreeState,
    styled: TreeState,
    pub empty: TreeState,
    pub note: String,
}

impl TreeDemo {
    pub fn new() -> Self {
        let (mut kids, mut names) = (HashMap::new(), HashMap::new());
        let mut roots = Vec::new();
        for (c, conn) in CONNS.iter().enumerate() {
            let r = c as NodeId + 1;
            roots.push(r);
            names.insert(r, (*conn).to_owned());
            let schemas: Vec<NodeId> = (0..SCHEMAS.len()).map(|k| r * 100 + k as NodeId).collect();
            for (k, &s) in schemas.iter().enumerate() {
                names.insert(s, SCHEMAS[k].to_owned());
                let tables: Vec<NodeId> = (0..TABLES.len()).map(|j| s * 100 + j as NodeId).collect();
                for (j, &t) in tables.iter().enumerate() {
                    names.insert(t, TABLES[j].to_owned());
                }
                kids.insert(s, tables);
            }
            kids.insert(r, schemas);
        }
        let status = HashMap::from([(1, NodeStatus::Connected), (2, NodeStatus::Idle), (3, NodeStatus::Error)]);
        let mut normal = TreeState::new();
        normal.set_expanded([1, 100]);
        let mut filtered = TreeState::new();
        filtered.set_filter("ord");
        let mut states = TreeState::new();
        states.set_expanded([1, 2, 3]);
        let mut styled = TreeState::new();
        styled.set_expanded([1, 100]);
        Self { roots, kids, names, status, generation: 0, normal, filtered, states, styled, empty: TreeState::new(), note: String::new() }
    }

    fn children(&self, id: NodeId) -> Children<'_> {
        self.kids.get(&id).map_or(Children::Leaf, |k| Children::Nodes(k))
    }

    /// Para a demo de estados: a 1ª conexão carregando, a 2ª com erro e a 3ª com mais.
    fn children_states(&self, id: NodeId) -> Children<'_> {
        match id {
            1 => Children::Loading,
            2 => Children::Error("conexão recusada (5432)"),
            3 => Children::Partial(&self.kids[&3][..2], 120),
            _ => self.children(id),
        }
    }

    fn label(&self, id: NodeId) -> std::borrow::Cow<'_, str> {
        self.names.get(&id).map_or("?".into(), |s| s.as_str().into())
    }

    fn icon(id: NodeId) -> Option<&'static str> {
        Some(match id {
            0..100 => "layout-list",
            100..10_000 => "folder",
            _ => "list",
        })
    }

    /// Move `ids` para antes/dentro/depois de `target` (só entre irmãos ou para dentro
    /// de um schema), subindo a geração.
    fn drop(&mut self, ids: &[NodeId], target: NodeId, pos: DropPosition) {
        for &id in ids {
            for list in self.kids.values_mut() {
                list.retain(|&k| k != id);
            }
            self.roots.retain(|&k| k != id);
        }
        let parent = self.kids.iter().find(|(_, l)| l.contains(&target)).map(|(p, _)| *p);
        match (pos, self.kids.get_mut(&target)) {
            (DropPosition::Inside, Some(list)) => list.extend_from_slice(ids),
            _ => {
                let list = match parent {
                    Some(p) => self.kids.get_mut(&p).expect("pai"),
                    None => &mut self.roots,
                };
                let at = list.iter().position(|&k| k == target).map_or(list.len(), |i| if pos == DropPosition::Before { i } else { i + 1 });
                for (k, &id) in ids.iter().enumerate() {
                    list.insert(at + k, id);
                }
            }
        }
        self.generation += 1;
    }
}

fn tree_frame(cx: &RenderCx<'_, Gallery>, body: Element<Gallery>, h: f32) -> Element<Gallery> {
    let t = cx.theme();
    div().w(420.0).h(h).p(4.0).rounded(t.radius).border(1.0, t.border).overflow_hidden().child(body)
}

pub fn tree_view(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.tree_demo;
    let muted = cx.theme().muted_foreground;
    let normal = TreeView::new("tv", &d.normal, |v: &mut Gallery| &mut v.tree_demo.normal, &d.roots, |n| d.children(n), |n| d.label(n))
        .generation(d.generation)
        .icon(TreeDemo::icon)
        .status(|n| d.status.get(&n).copied())
        .draggable(|n| n >= 100)
        .on_drop(|v: &mut Gallery, ids, target, pos, _| {
            v.tree_demo.drop(ids, target, pos);
            v.tree_demo.note = format!("Soltou {} nó(s) {pos:?} de {target}", ids.len());
        })
        .on_activate(|v: &mut Gallery, n, _| {
            // Conexão: alterna conectando ↔ conectada (o ponto pulsa e vai à cor por mola).
            if let Some(s) = v.tree_demo.status.get_mut(&n) {
                *s = if *s == NodeStatus::Connecting { NodeStatus::Connected } else { NodeStatus::Connecting };
            }
            v.tree_demo.note = format!("Ativou {n}");
        })
        .on_context_menu(|v: &mut Gallery, n, p, _| v.tree_demo.note = format!("Menu de {n} em ({:.0}, {:.0})", p.x, p.y))
        .on_select(|v: &mut Gallery, sel, _| v.tree_demo.note = format!("{} escolhido(s)", sel.len()))
        .render(cx);
    let filtered = TreeView::new("tv-filtro", &d.filtered, |v: &mut Gallery| &mut v.tree_demo.filtered, &d.roots, |n| d.children(n), |n| d.label(n))
        .generation(d.generation)
        .icon(TreeDemo::icon)
        .render(cx);
    let states = TreeView::new("tv-estados", &d.states, |v: &mut Gallery| &mut v.tree_demo.states, &d.roots, |n| d.children_states(n), |n| d.label(n))
        .icon(TreeDemo::icon)
        .status(|n| (n == 1).then_some(NodeStatus::Connecting))
        .on_retry(|v: &mut Gallery, n, _| v.tree_demo.note = format!("Tentar de novo em {n}"))
        .on_load_more(|v: &mut Gallery, n, _| v.tree_demo.note = format!("Carregar mais de {n}"))
        .render(cx);
    let (primary, tag) = (cx.theme().primary, cx.theme().warning);
    let styled = TreeView::new("tv-linha", &d.styled, |v: &mut Gallery| &mut v.tree_demo.styled, &d.roots, |n| d.children(n), |n| d.label(n))
        .generation(d.generation)
        .icon(TreeDemo::icon)
        .icon_color(|n| if d.styled.is_selected(n) { Some(primary) } else { (n == 1).then_some(tag) })
        .label_weight(|n| (n < 100).then_some(500))
        .detail(|n| d.kids.get(&n).map(|k| k.len().to_string().into()))
        .detail_right(true)
        .detail_color(|n| (n == 1).then_some(tag))
        .status(|n| d.status.get(&n).copied())
        .status_color(|n| (n == 1).then_some(primary))
        .tooltip(|n| (n >= 10_000).then(|| format!("Tabela {}: clique abre os dados", d.label(n)).into()))
        .toggle_on_click_if(|n| n < 10_000)
        .on_click(|v: &mut Gallery, n, _| v.tree_demo.note = format!("Clicou em {n}"))
        .detail_font(higanbana_gpui::element::CODE_FONT)
        .indent(14.0)
        .row_inset(6.0, 1.0)
        .render(cx);
    let empty = TreeView::new("tv-vazia", &d.empty, |v: &mut Gallery| &mut v.tree_demo.empty, &[], |_| Children::Leaf, |_| "".into())
        .empty(text("Nenhuma conexão").text_color(muted))
        .render(cx);
    let note = if d.note.is_empty() { "Setas, Enter, letras (type-ahead), ⌘/Ctrl e Shift escolhem; arraste tabelas e schemas; duplo clique numa conexão alterna o status.".to_owned() } else { d.note.clone() };
    vec![
        preview(cx, "Normal", div().flex_col().gap(8.0).child(tree_frame(cx, normal, 320.0)).child(text(note).text_size(12.0).text_color(muted))),
        preview(cx, "Filtrada por \"ord\" (ancestrais abertos, trecho destacado)", tree_frame(cx, filtered, 260.0)),
        preview(cx, "Carregando, erro e carregar mais", tree_frame(cx, states, 200.0)),
        preview(cx, "Linha com a cara do app: cor do ícone, peso, detalhe à direita em mono, recuo e fundo afastado, cores, dica e clique na linha", tree_frame(cx, styled, 260.0)),
        preview(cx, "Vazia", tree_frame(cx, empty, 100.0)),
    ]
}
