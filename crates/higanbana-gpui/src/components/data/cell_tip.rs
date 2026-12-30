//! Dica da célula sob o mouse: o valor inteiro de um texto cortado ou de várias linhas.
use crate::element::{div, overlay, text, Anchor, Element, ElementId, Overlay};
use crate::style::Styled;
use crate::theme::Theme;
use std::borrow::Cow;

/// Um valor enorme (JSON, texto longo) não cabe numa dica, e medir tudo travaria o mouse.
const TIP_CHARS: usize = 2000;
const TIP_LINES: u32 = 24;

/// Texto da dica para `s` numa célula com `room` px livres; `None` se ele já aparece inteiro.
pub(super) fn tip_text(s: &str, room: f32, measure: impl FnOnce(&str) -> f32) -> Option<Cow<'static, str>> {
    // Uma quebra no fim não esconde nada.
    let body = s.trim_end_matches(['\n', '\r']);
    let long = body.char_indices().nth(TIP_CHARS).is_some();
    (body.contains('\n') || long || measure(body) > room).then(|| Cow::Owned(body.to_owned()))
}

/// Balão da dica, preso à célula `id`. O que passa do limite termina em "…".
pub(super) fn cell_tip<V: 'static>(id: ElementId, s: Cow<'static, str>, t: &Theme) -> Overlay<V> {
    let s = match s.char_indices().nth(TIP_CHARS) {
        Some((end, _)) => Cow::Owned(format!("{}…", &s[..end])),
        None => s,
    };
    let body: Element<V> = text(s).line_clamp(TIP_LINES);
    let tip = div().max_w(420.0).px(8.0).py(4.0).rounded(t.radius - 2.0).bg(t.popover).border(1.0, t.border).text_size(t.typography.xs).text_color(t.popover_foreground).child(body);
    overlay(Anchor::below(id), tip)
}

#[cfg(test)]
mod tests {
    use super::tip_text;

    #[test]
    fn dica_so_quando_algo_fica_escondido() {
        let tip = |s: &str| tip_text(s, 50.0, |s| s.len() as f32 * 10.0);
        assert_eq!(tip("curto"), None);
        assert_eq!(tip("curto\n"), None, "quebra no fim não esconde nada");
        assert_eq!(tip("comprido").as_deref(), Some("comprido"));
        assert_eq!(tip("a\nb").as_deref(), Some("a\nb"), "estreito, mas a célula só mostra a primeira linha");
        assert!(tip_text(&"é".repeat(5000), 50.0, |_| unreachable!("não mede um valor enorme")).is_some());
    }
}
