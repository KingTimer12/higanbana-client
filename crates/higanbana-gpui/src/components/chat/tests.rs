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

/// Dois ou mais quadros de verdade: o painel lê o layout do quadro anterior.
struct Screen {
    t: crate::Tree<V>,
    /// O último render pediu outro quadro.
    again: bool,
}

impl Screen {
    fn new() -> Self {
        Self { t: crate::Tree::new(), again: false }
    }

    fn frame(&mut self, f: impl FnOnce(&mut RenderCx<'_, V>) -> Element<V>) {
        let mut a = Animator::default();
        let view = crate::size(300.0, 400.0);
        let root = with_cx(&mut a, |cx| {
            cx.load_tree_state(&self.t, view);
            let e = f(cx);
            self.again = cx.wake.is_some();
            div().w(300.0).h(400.0).child(e)
        });
        self.t.rebuild(root, &crate::TextStyle::default(), view, &mut crate::layout::FakeMeasurer);
    }

    /// Quadros até ninguém pedir mais (falha se nunca sossega).
    fn settle(&mut self, v: &V, lines: usize) {
        for _ in 0..6 {
            self.frame(|cx| tools(v, lines, cx));
            if !self.again {
                return;
            }
        }
        panic!("pede quadros sem parar");
    }

    fn y_of(&self, i: usize) -> f32 {
        self.t.rect(self.t.find(ChatPanel::<V>::message_id("c", i)).expect("mensagem na tela")).origin.y
    }
}

/// O item do app tem `lines` linhas de 20 px.
fn tools(v: &V, lines: usize, cx: &mut RenderCx<'_, V>) -> Element<V> {
    ChatPanel::new("c", &v.chat, |v: &mut V| &mut v.chat)
        .entry(|key, _| div().flex_col().children((0..lines).map(|i| div().h(20.0).flex_shrink_0().child(text(format!("ferramenta {key}.{i}"))))))
        .render(cx)
}

#[test]
fn item_do_app_fica_na_lista_com_a_altura_do_conteudo() {
    let mut v = V::default();
    v.chat.push(ChatRole::User, "pergunta");
    v.chat.push_entry(7);
    v.chat.push(ChatRole::Assistant, "depois");
    let mut s = Screen::new();
    s.settle(&v, 5);
    assert_eq!(v.chat.height(1, 0.0), 100.0);
    assert!(s.y_of(2) >= s.y_of(1) + 100.0);
    // Abrir uma dobra: o app não avisa nada, o painel percebe.
    s.settle(&v, 8);
    assert_eq!(v.chat.height(1, 0.0), 160.0);
    s.settle(&v, 1);
    assert_eq!(v.chat.height(1, 0.0), 20.0);
    assert!(s.y_of(2) < s.y_of(1) + 60.0, "encolheu junto");
}

#[test]
fn texto_que_cresce_uma_vez_so_e_medido_com_o_conteudo_novo() {
    let mut v = V::default();
    v.chat.start_stream();
    v.chat.append("curto");
    let mut s = Screen::new();
    s.settle(&v, 0);
    let before = v.chat.height(0, 0.0);
    v.chat.append("\n\nmais\n\nlinhas\n\naqui");
    v.chat.finish_stream();
    s.settle(&v, 0);
    assert!(v.chat.height(0, 0.0) > before * 2.0, "{before} → {}", v.chat.height(0, 0.0));
    v.chat.set_text(0, "curto");
    s.settle(&v, 0);
    assert_eq!(v.chat.height(0, 0.0), before);
}

#[test]
fn item_do_app_separa_as_respostas_do_streaming() {
    let mut s = ChatState::new();
    s.start_stream();
    s.append("vou olhar");
    s.push_entry(1);
    assert!(!s.is_streaming());
    s.set_busy(true);
    assert!(s.is_busy(), "rodando a ferramenta");
    s.append("achei");
    let got: Vec<_> = s.messages().iter().map(|m| (m.role, m.text().to_owned())).collect();
    assert_eq!(got, [(ChatRole::Assistant, "vou olhar".into()), (ChatRole::Entry(1), String::new()), (ChatRole::Assistant, "achei".into())]);
    assert!(s.is_streaming());
    s.truncate(1);
    assert_eq!(s.len(), 1);
    s.clear();
    assert!(!s.is_busy() && s.is_empty());
}

#[test]
fn inserir_so_nos_blocos_da_linguagem_escolhida() {
    let mut v = V::default();
    v.chat.push(ChatRole::Assistant, "```sql\nSELECT 1;\n```\n\n```bash\nls\n```");
    let mut a = Animator::default();
    let e = with_cx(&mut a, |cx| {
        cx.viewport = crate::size(300.0, 400.0);
        div().w(300.0).h(400.0).child(ChatPanel::new("c", &v.chat, |v: &mut V| &mut v.chat).on_insert(|_, _, _| {}).insert_when(|l| l == "sql").render(cx))
    });
    let t = build(e);
    let shown = |s: &str| (0..t.len()).filter(|&i| t.text_shown(i) == s).count();
    assert_eq!((shown("Copiar"), shown("Inserir no editor")), (2, 1));
}

#[test]
fn ocupado_mostra_parar_e_pontos_e_desligado_nao_envia() {
    let mut v = V::default();
    v.chat.push_entry(1);
    v.chat.set_busy(true);
    let view = |v: &V, off: bool| {
        let mut a = Animator::default();
        with_cx(&mut a, |cx| {
            cx.viewport = crate::size(300.0, 200.0);
            div().w(300.0).h(200.0).child(ChatPanel::new("c", &v.chat, |v: &mut V| &mut v.chat).on_stop(|_, _| {}).on_send(|v, t, _| v.inserted.push(t.to_owned())).accessory(text("com esquema")).disabled(off).render(cx))
        })
    };
    let t = build(view(&v, false));
    let r = paint(&t);
    assert!(r.texts.iter().any(|s| s == "Parar") && r.texts.iter().any(|s| s == "com esquema"), "{:?}", r.texts);
    assert_eq!((0..t.len()).filter(|&i| t.rect(i).size.width == 6.0 && t.rect(i).size.height == 6.0).count(), 3);
    v.chat.set_busy(false);
    v.chat.input.set_text("oi");
    for (off, want) in [(true, 0), (false, 1)] {
        let mut t = build(view(&v, off));
        t.focus(ChatPanel::<V>::input_id("c"));
        t.key_down(&crate::components::form::test_util::key(Key::Enter), &mut v, &mut EventCx::default());
        assert_eq!(v.inserted.len(), want, "desligado: {off}");
    }
}

#[test]
fn texto_do_usuario_pode_aparecer_como_foi_digitado() {
    let said = "select a * b * c\n# não é título\n```sql\nx\n```";
    let mut s = ChatState::new().plain_user(true);
    s.push(ChatRole::User, said);
    s.push(ChatRole::Assistant, "**oi**");
    let shown = |s: &ChatState, i: usize| s.messages()[i].rich(0).unwrap().text().to_owned();
    assert_eq!(shown(&s, 0), said);
    assert_eq!((s.messages()[0].parts().len(), shown(&s, 1).as_str()), (1, "oi"), "a resposta segue em markdown");
    s.set_text(0, "2 * 3 * 4");
    assert_eq!(shown(&s, 0), "2 * 3 * 4");
    s.set_text(0, "  \n");
    assert!(s.messages()[0].parts().is_empty());
    // Ligar depois refaz o que já estava lá e mede de novo.
    s.set_text(0, "**x**");
    s.record_height(0, 10.0);
    s.set_plain_user(false);
    assert_eq!((shown(&s, 0).as_str(), s.messages()[0].text()), ("x", "**x**"));
    assert!(s.needs_measure(0));
}

#[test]
fn placeholder_da_entrada_muda_a_cada_render() {
    let v = V::default();
    let shown = |p: Option<&'static str>| {
        let mut a = Animator::default();
        let e = with_cx(&mut a, |cx| {
            cx.viewport = crate::size(300.0, 200.0);
            let mut c = ChatPanel::new("c", &v.chat, |v: &mut V| &mut v.chat);
            if let Some(p) = p {
                c = c.placeholder(p);
            }
            div().w(300.0).h(200.0).child(c.render(cx))
        });
        paint(&build(e)).texts
    };
    assert!(shown(None).iter().any(|s| s == "Escreva uma mensagem…"), "{:?}", shown(None));
    let off = shown(Some("Ligue o agente"));
    assert!(off.iter().any(|s| s == "Ligue o agente") && !off.iter().any(|s| s == "Escreva uma mensagem…"), "{off:?}");
}
