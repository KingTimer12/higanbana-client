//! `measure_text` nos contextos, com o `FakeMeasurer` instalado.
use super::services::{install, Services};
use super::{EventCx, RenderCx};
use crate::anim::Animator;
use crate::geometry::Size;
use crate::gfx::{BackendKind, Stats};
use crate::layout::FakeMeasurer;
use crate::layout::TextMeasurer;
use crate::style::TextStyle;
use crate::theme::Theme;
use std::cell::RefCell;
use std::rc::Rc;

/// Guarda a família de cada medição (para conferir a padrão).
struct Spy(Rc<RefCell<Vec<String>>>);

impl TextMeasurer for Spy {
    fn measure(&mut self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Size {
        self.0.borrow_mut().push(style.font.family.to_string());
        FakeMeasurer.measure(text, style, max_width)
    }
}

#[test]
fn event_cx_mede_com_o_medidor_instalado() {
    let _g = install(Rc::new(Services::new(FakeMeasurer, "Inter")));
    let cx = EventCx::default();
    // FakeMeasurer: largura = chars * size/2, altura = size + 2, sem quebrar.
    assert_eq!(cx.measure_text("abcd", 10.0, None), Size { width: 20.0, height: 12.0 });
    assert_eq!(cx.measure_text("", 10.0, Some("Mono")), Size { width: 0.0, height: 12.0 });
}

#[test]
fn familia_padrao_e_a_do_servico_ou_do_tema() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let _g = install(Rc::new(Services::new(Spy(log.clone()), "Inter")));
    EventCx::default().measure_text("a", 12.0, None);
    EventCx::default().measure_text("a", 12.0, Some("Mono"));
    let theme = Theme::dark();
    let mut anim = Animator::default();
    let cx = RenderCx::<()>::new(&theme, BackendKind::Auto, &[], Stats::default(), &mut anim);
    assert_eq!(cx.measure_text("abc", 12.0, None).width, 18.0);
    assert_eq!(*log.borrow(), ["Inter", "Mono", theme.typography.family]);
}

#[test]
fn sem_medidor_devolve_zero_e_guarda_restaura() {
    assert_eq!(EventCx::default().measure_text("abc", 12.0, None), Size::default());
    {
        let _g = install(Rc::new(Services::new(FakeMeasurer, "Inter")));
        assert!(EventCx::default().measure_text("abc", 12.0, None).width > 0.0);
    }
    assert_eq!(EventCx::default().measure_text("abc", 12.0, None), Size::default());
}

/// Área de transferência em memória compartilhada com o teste.
#[derive(Clone, Default)]
struct MemClip(Rc<RefCell<Option<String>>>);

impl crate::text_input::Clipboard for MemClip {
    fn set_text(&mut self, text: &str) {
        *self.0.borrow_mut() = Some(text.to_owned());
    }

    fn get_text(&mut self) -> Option<String> {
        self.0.borrow().clone()
    }
}

#[test]
fn clipboard_no_event_cx_usa_o_falso() {
    let clip = MemClip::default();
    let _g = install(Rc::new(Services::new(FakeMeasurer, "Inter").with_clipboard(clip.clone())));
    let mut cx = EventCx::default();
    assert_eq!(cx.clipboard_get_text(), None);
    cx.clipboard_set_text("olá");
    assert_eq!(clip.0.borrow().as_deref(), Some("olá"));
    assert_eq!(cx.clipboard_get_text().as_deref(), Some("olá"));
    use crate::text_input::ClipboardItem;
    cx.clipboard_write(&ClipboardItem::text("item"));
    assert_eq!(cx.clipboard_read(), Some(ClipboardItem::text("item")));
    assert_eq!(cx.clipboard_read().unwrap().as_text(), Some("item"));
    // Item rico no falso: só o texto (ou o TSV, sem texto) vai adiante.
    cx.clipboard_write(&ClipboardItem::text("t").html("<b>t</b>").tsv("a\tb"));
    assert_eq!(cx.clipboard_get_text().as_deref(), Some("t"));
    cx.clipboard_write(&ClipboardItem::default().tsv("a\tb"));
    assert_eq!(cx.clipboard_get_text().as_deref(), Some("a\tb"));
    let rich = ClipboardItem::text("t").html("<i>h</i>").tsv("x");
    assert_eq!((rich.as_text(), rich.as_html(), rich.as_tsv()), (Some("t"), Some("<i>h</i>"), Some("x")));
    assert!(ClipboardItem::default().is_empty() && !rich.is_empty());
}
