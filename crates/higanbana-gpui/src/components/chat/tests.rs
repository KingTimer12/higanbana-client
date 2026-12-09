//! ChatPanel: divisão markdown × código, streaming, cache de alturas, seguir o fim,
//! pontos do indicador e render (vazio, blocos de código).
use super::*;
use crate::anim::Animator;
use crate::components::basic::Component;
use crate::components::form::test_util::{build, paint, with_cx};
use crate::prelude::*;

fn code(lang: &str, c: &str) -> Segment {
    Segment::Code { lang: lang.into(), code: c.into() }
}

#[test]
fn divide_texto_e_blocos_de_codigo() {
    let md = "Veja:\n\n```sql\nSELECT 1;\nSELECT 2;\n```\nPronto.";
    assert_eq!(split_segments(md), vec![Segment::Text("Veja:".into()), code("sql", "SELECT 1;\nSELECT 2;"), Segment::Text("Pronto.".into())]);
    assert_eq!(split_segments("```\nx\n```"), vec![code("", "x")]);
    assert!(split_segments("  \n\n").is_empty());
}

#[test]
fn bloco_sem_fechamento_vai_ate_o_fim() {
    assert_eq!(split_segments("a\n```rust\nfn main() {"), vec![Segment::Text("a".into()), code("rust", "fn main() {")]);
}

#[test]
fn streaming_acumula_e_so_a_ultima_fica_suja() {
    let mut s = ChatState::new();
    s.push(ChatRole::User, "oi");
    assert!(s.record_height(0, 40.0));
    assert!(!s.record_height(0, 40.2), "diferença < 0,5 não conta");
    s.start_stream();
    assert!(s.is_streaming());
    assert!(s.needs_measure(1) && !s.needs_measure(0));
    assert!(s.record_height(1, 30.0));
    assert!(!s.needs_measure(1));
    s.append("Olá, ");
    s.append("mundo\n```sql\nSELECT");
    assert!(s.needs_measure(1) && !s.needs_measure(0), "só a última é re-medida");
    let m = &s.messages()[1];
    assert_eq!(m.text(), "Olá, mundo\n```sql\nSELECT");
    assert_eq!(m.parts().len(), 2);
    assert_eq!(m.rich(0).map(|r| r.text().to_owned()).as_deref(), Some("Olá, mundo"));
    assert!(m.rich(0).is_some_and(|r| r.is_read_only()));
    s.finish_stream();
    assert!(!s.is_streaming());
}

#[test]
fn eixo_usa_medidas_e_estimativa_e_largura_invalida() {
    let mut s = ChatState::new();
    s.push(ChatRole::User, "a");
    s.push(ChatRole::Assistant, "b");
    s.record_height(0, 20.0);
    let a = s.axis(50.0, 10.0);
    assert_eq!(a.offset(1), 30.0);
    assert_eq!(a.total(), 80.0);
    s.set_width(300.0);
    assert!(s.needs_measure(0), "largura nova esquece as alturas");
    assert_eq!(s.height(0, 50.0), 50.0);
}

#[test]
fn entrada_aparada_e_esvaziada() {
    let mut s = ChatState::new();
    s.input.set_text("   ");
    assert_eq!(s.take_input(), None);
    s.input.set_text("  oi\n");
    assert_eq!(s.take_input().as_deref(), Some("oi"));
    assert!(s.input.is_empty());
    assert!(s.text_mut(9, 9).is_empty(), "índice sumido cai no rascunho");
}

#[test]
fn segue_o_fim_enquanto_estiver_no_fim() {
    assert!(keep_following(false, 0.0, 100.0, 100.0), "no fim");
    assert!(keep_following(true, 100.0, 100.0, 180.0), "cresceu embaixo: continua");
    assert!(!keep_following(true, 100.0, 60.0, 180.0), "rolou para cima: para");
    assert!(!keep_following(false, 60.0, 60.0, 180.0));
}

#[test]
fn pontos_acendem_em_sequencia() {
    for k in 0..3 {
        for p in [0.0, 0.25, 0.5, 0.9, 1.0] {
            let a = dot_alpha(p, k);
            assert!((0.3..=1.0).contains(&a), "{a}");
        }
    }
    assert_eq!(dot_alpha(0.5, 0), 1.0);
    assert!(dot_alpha(0.5, 0) > dot_alpha(0.5, 1));
    assert_eq!(dot_alpha(0.5 + 1.0 / 3.0, 1), 1.0);
}

#[derive(Default)]
struct V {
    chat: ChatState,
    inserted: Vec<String>,
}

fn panel(v: &V, insert: bool) -> Element<V> {
    let mut a = Animator::default();
    with_cx(&mut a, |cx| {
        cx.viewport = crate::size(300.0, 200.0);
        let mut p = ChatPanel::new("c", &v.chat, |v: &mut V| &mut v.chat).empty("Comece uma conversa", "Pergunte algo.");
        if insert {
            p = p.on_insert(|v: &mut V, c, _| v.inserted.push(c.to_owned()));
        }
        div().w(300.0).h(200.0).child(p.render(cx))
    })
}

#[test]
fn vazio_mostra_o_estado_vazio() {
    let v = V::default();
    let r = paint(&build(panel(&v, false)));
    assert!(r.texts.iter().any(|s| s == "Comece uma conversa"), "{:?}", r.texts);
    assert!(r.texts.iter().any(|s| s == "Enviar"), "{:?}", r.texts);
}

#[test]
fn bloco_de_codigo_tem_copiar_e_inserir() {
    let mut v = V::default();
    v.chat.push(ChatRole::Assistant, "```sql\nSELECT 1;\n```");
    let r = paint(&build(panel(&v, true)));
    for want in ["sql", "SELECT 1;", "Copiar", "Inserir no editor"] {
        assert!(r.texts.iter().any(|s| s == want), "{want}: {:?}", r.texts);
    }
    let r = paint(&build(panel(&v, false)));
    assert!(!r.texts.iter().any(|s| s == "Inserir no editor"), "sem callback, sem botão");
}

#[test]
fn streaming_vazio_mostra_pontos() {
    let mut v = V::default();
    v.chat.start_stream();
    let t = build(panel(&v, false));
    let dots = (0..t.len()).filter(|&i| t.rect(i).size.width == 6.0 && t.rect(i).size.height == 6.0).count();
    assert_eq!(dots, 3);
}
