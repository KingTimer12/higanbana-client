//! TextArea e RichEditor: à esquerda um editor rico (barra de ferramentas, atalhos de
//! markdown, tarefas, links, cores) e o markdown gerado; à direita uma área de texto
//! que cresce até 6 linhas, com contador e envio por Ctrl+Enter.
//!
//! `cargo run -p higanbana-gpui --example text_editors`
use higanbana_gpui::components::{Component, RichEditor, TextArea};
use higanbana_gpui::prelude::*;
use higanbana_gpui::size;

const NOTE: &str = "# Notas da reunião

Texto **rico** com *itálico*, ~~riscado~~, `código` e [um link](https://example.com). Digite `# ` para título, `- ` para lista, `[] ` para tarefa e `**assim**` para negrito.

## Pendências

- [x] Portar o editor SQL
- [ ] Revisar o layout com quebra de linha
- [ ] Exportar para HTML

1. Primeiro
2. Segundo
  - detalhe aninhado

> Citação: o que não se mede não se melhora.

```
fn main() {
    println!(\"olá\");
}
```";

struct Demo {
    note: RichTextState,
    bio: TextAreaState,
    sent: Vec<String>,
    status: String,
}

impl View for Demo {
    fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self> {
        let t = cx.theme();
        let editor = RichEditor::new("nota", &self.note, |d: &mut Demo| &mut d.note)
            .placeholder("Escreva…")
            .status_bar(true)
            .on_change(|d, _| d.status = "editado".into())
            .on_link(|d, url, _| d.status = format!("abrir {url}"))
            .render(cx)
            .flex_1()
            .min_h(0.0);
        let md = self.note.to_markdown();
        let preview = div()
            .h(150.0)
            .flex_shrink_0()
            .p(10.0)
            .rounded(t.radius)
            .bg(t.muted.alpha(0.5))
            .overflow_hidden()
            .text_size(11.5)
            .font_family("Consolas")
            .text_color(t.muted_foreground)
            .child(text(md));
        let left = div().flex_col().flex_1().min_w(0.0).gap(8.0).child(editor).child(preview);
        let area = TextArea::new("bio", &self.bio, |d: &mut Demo| &mut d.bio)
            .placeholder("Mensagem… (Ctrl+Enter envia)")
            .rows(3)
            .max_rows(6)
            .max_length(280)
            .on_submit(|d, text, _| {
                if !text.trim().is_empty() {
                    d.sent.push(text.trim().to_owned());
                    d.bio.set_text("");
                }
            })
            .render(cx);
        let mut sent = div().flex_col().gap(6.0);
        for s in self.sent.iter().rev().take(6) {
            sent = sent.child(div().p(8.0).rounded(t.radius).bg(t.secondary).text_size(t.typography.sm).child(text(s.clone())));
        }
        let next_theme = t.toggled();
        let right = div()
            .w(320.0)
            .flex_shrink_0()
            .flex_col()
            .gap(10.0)
            .child(div().text_size(t.typography.sm).font_weight(600).child("Área de texto"))
            .child(area)
            .child(sent)
            .child(div().flex_1())
            .child(
                div()
                    .flex_row()
                    .justify_between()
                    .text_size(t.typography.xs)
                    .text_color(t.muted_foreground)
                    .child(text(self.status.clone()))
                    .child(div().cursor_pointer().child(if t.dark { "Tema claro" } else { "Tema escuro" }).on_click(move |_, _, cx| cx.set_theme(next_theme.clone()))),
            );
        div().size_full().flex_row().gap(16.0).p(16.0).bg(t.background).text_color(t.foreground).child(left).child(right)
    }
}

fn main() {
    let view = Demo { note: RichTextState::from_markdown(NOTE), bio: TextAreaState::new(), sent: Vec::new(), status: "pronto".into() };
    let opts = WindowOptions { title: "higanbana-gpui · editores de texto".into(), size: size(1100.0, 720.0), resizable: true, ..Default::default() };
    if let Err(e) = App::new().run(opts, view) {
        eprintln!("erro: {e}");
    }
}
