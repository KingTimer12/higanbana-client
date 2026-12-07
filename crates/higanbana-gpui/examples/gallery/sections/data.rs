//! Seção da DataGrid: grade com dados, linhas coloridas e edição; vazia; carregando.
use super::preview;
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

const ROWS: usize = 10_000;
const NAMES: [&str; 6] = ["Frieren", "Himmel", "Fern", "Stark", "Heiter", "Eisen"];

fn columns() -> Vec<GridColumn> {
    vec![
        GridColumn::new("id").numeric().width(80.0),
        GridColumn::new("nome"),
        GridColumn::new("idade").numeric(),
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
    let grid = DataGrid::new("dg", &v.grid, |v: &mut Gallery| &mut v.grid, columns(), ROWS, |r, c| content(v, r, c))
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
            let text = sel.to_delimited('\t', None, |c| raw(v, c));
            cx.clipboard_set_text(&text);
            v.grid_note = format!("Copiou {} células", sel.len());
        })
        .on_follow(|v: &mut Gallery, cell, _| v.grid_note = format!("Seguiu o link de {cell:?}"))
        .on_context_menu(|v: &mut Gallery, sel, p, _| v.grid_note = format!("Menu em ({:.0}, {:.0}) com {} células", p.x, p.y, sel.len()))
        .render(cx);
    let note = if v.grid_note.is_empty() { "Duplo clique, Enter ou F2 editam nome, idade e observação. ⌘/Ctrl+clique segue o link.".to_owned() } else { v.grid_note.clone() };
    let empty = DataGrid::new("dg-vazia", &v.grid_empty, |v: &mut Gallery| &mut v.grid_empty, columns(), 0, |_, _| CellContent::Null).render(cx);
    let loading = DataGrid::new("dg-carregando", &v.grid_loading, |v: &mut Gallery| &mut v.grid_loading, columns(), 3, |r, c| content(v, r, c)).loading(true).render(cx);
    let muted = t.muted_foreground;
    vec![
        preview(cx, "10 mil linhas, tons de linha e edição", div().flex_col().gap(8.0).child(frame(cx, grid, 360.0)).child(text(note).text_size(12.0).text_color(muted))),
        preview(cx, "Vazia", frame(cx, empty, 160.0)),
        preview(cx, "Carregando", frame(cx, loading, 220.0)),
    ]
}
