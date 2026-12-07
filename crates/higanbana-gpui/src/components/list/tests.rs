//! Lista virtual (só constrói o que aparece) e `on_visible`.
use super::{item_offset, visible_range, VirtualList};
use crate::anim::Animator;
use crate::components::form::test_util::{build, with_cx};
use crate::cx::EventCx;
use crate::prelude::*;
use crate::element::ElementId;
use std::sync::Arc;

#[derive(Default)]
struct V {
    vistos: Vec<&'static str>,
}

#[test]
fn vazia_nao_constroi_nada() {
    let r = visible_range(&[], 0.0, 0.0, 400.0);
    assert_eq!((r.start, r.end, r.total), (0, 0, 0.0));
}

#[test]
fn so_constroi_visiveis() {
    let h = vec![40.0; 1000];
    let r = visible_range(&h, 0.0, 2000.0, 400.0);
    // Visíveis: 50..60; com uma tela de folga para cada lado: 40..70.
    assert_eq!((r.start, r.end), (40, 70));
    assert_eq!(r.top, 1600.0);
    assert_eq!(r.total, 40_000.0);
}

#[test]
fn alturas_variaveis_offset_certo() {
    let h = [10.0, 20.0, 30.0, 40.0];
    assert_eq!(item_offset(&h, 2.0, 0), 0.0);
    assert_eq!(item_offset(&h, 2.0, 2), 34.0);
    let r = visible_range(&h, 2.0, 0.0, 15.0);
    assert_eq!(r.start, 0);
    assert_eq!(r.total, 106.0);
}

#[test]
fn scroll_to_item_alem_do_fim_limita() {
    let h = [40.0; 3];
    assert_eq!(item_offset(&h, 0.0, 99), 120.0);
}

#[test]
fn render_chama_so_os_itens_da_faixa() {
    let mut anim = Animator::default();
    let mut chamados = Vec::new();
    with_cx::<V, _>(&mut anim, |cx| {
        cx.scroll = vec![(ElementId::from("lista"), 2000.0, 39_600.0)];
        cx.scroll_view = vec![(ElementId::from("lista"), 400.0, crate::geometry::size(100.0, 400.0))];
        let heights: Arc<[f32]> = vec![40.0; 1000].into();
        let _ = VirtualList::new("lista", heights).render(cx, |i, _| {
            chamados.push(i);
            div().h(40.0)
        });
    });
    assert_eq!(chamados.first(), Some(&40));
    assert_eq!(chamados.len(), 30);
}

#[test]
fn on_visible_dispara_uma_vez() {
    let root = div().flex_col().child(div().h(50.0).child(on_visible(0.0, |v: &mut V, _| v.vistos.push("a"))));
    let mut t = build::<V>(root);
    let mut v = V::default();
    let mut cx = EventCx::default();
    for f in t.take_visible() {
        f(&mut v, &mut cx);
    }
    assert!(t.take_visible().is_empty(), "consumido na primeira vez");
    assert_eq!(v.vistos, vec!["a"]);
}

#[test]
fn on_visible_fora_nao_dispara() {
    // A janela de teste tem 200 px de altura; o filho está em y = 500.
    let root = div().flex_col().child(div().h(500.0).flex_shrink_0()).child(div().h(20.0).flex_shrink_0().child(on_visible(100.0, |v: &mut V, _| v.vistos.push("b"))));
    let mut t = build::<V>(root);
    assert!(t.take_visible().is_empty());
}

#[test]
fn on_visible_margem_alcanca() {
    let root = div().flex_col().child(div().h(250.0).flex_shrink_0()).child(div().h(20.0).flex_shrink_0().child(on_visible(100.0, |v: &mut V, _| v.vistos.push("c"))));
    let mut t = build::<V>(root);
    assert_eq!(t.take_visible().len(), 1);
}

#[test]
fn ids_sob_o_mouse_com_on_hover() {
    let root = div().flex_col().child(div().id("card").h(50.0).on_hover(|_: &mut V, _, _| {}).child(div().h(20.0)));
    let mut t = build::<V>(root);
    let mut v = V::default();
    t.pointer_move(crate::point(5.0, 5.0), crate::Modifiers::default(), &mut v, &mut EventCx::default());
    assert_eq!(t.hovered_ids(), vec![ElementId::from("card")]);
    t.pointer_move(crate::point(5.0, 150.0), crate::Modifiers::default(), &mut v, &mut EventCx::default());
    assert!(t.hovered_ids().is_empty());
}

/// Diagnóstico do "flick": rola em passos pequenos e confere, a cada quadro, que os itens
/// construídos cobrem a janela visível e ficam na posição esperada.
#[test]
fn rolar_nao_deixa_buraco() {
    use crate::anim::Animator;
    use crate::cx::RenderCx;
    use crate::gfx::BackendKind;
    use crate::layout::FakeMeasurer;
    use crate::{size, TextStyle, Tree};
    let heights: Arc<[f32]> = (0..10_000).map(|i| if i % 7 == 0 { 56.0 } else { 36.0 }).collect::<Vec<_>>().into();
    let theme = Theme::dark();
    let mut anim = Animator::default();
    let mut tree: Tree<V> = Tree::default();
    let mut frame = |tree: &mut Tree<V>, anim: &mut Animator| {
        anim.begin();
        let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Default::default(), anim);
        cx.viewport = size(800.0, 600.0);
        (cx.scroll, cx.scroll_view, cx.scroll_xy) = tree.scroll_info();
        let h = heights.clone();
        let lista = VirtualList::new("lista", heights.clone()).gap(2.0).render(&mut cx, |i, _| div().id(("it", i)).h(h[i]).px(12.0).items_center().child(text(format!("Item {i}"))).child(div().ml(8.0).child(text(if i % 7 == 0 { "alto" } else { "" }))));
        let root = div().w(320.0).h(280.0).child(lista);
        anim.end();
        tree.rebuild(root, &TextStyle::default(), size(800.0, 600.0), &mut FakeMeasurer);
    };
    frame(&mut tree, &mut anim);
    frame(&mut tree, &mut anim);
    for passo in 0..400 {
        let alvo = tree.scroll_offset("lista") + 7.0; tree.scroll_to("lista", alvo);
        frame(&mut tree, &mut anim);
        let off = tree.scroll_offset("lista");
        if passo == 399 { assert!(off > 1000.0, "rolou só {off}"); }
        // Item que deveria estar no topo e onde ele aparece na tela.
        let (mut y, mut i) = (0.0f32, 0usize);
        while y + heights[i] <= off { y += heights[i] + 2.0; i += 1; }
        let n = tree.find(("it", i)).unwrap_or_else(|| panic!("passo {passo}: item {i} (topo) não construído, off={off}"));
        let r = tree.rect(n);
        assert!((r.origin.y - (y - off)).abs() < 0.5, "passo {passo}: item {i} em y={} esperado {}", r.origin.y, y - off);
    }
}

/// Item com conteúdo menor que a altura declarada: a lista continua alinhada às alturas
/// declaradas (antes o conteúdo "descia" quando o primeiro item da faixa mudava).
#[test]
fn item_menor_que_a_altura_declarada_nao_desloca() {
    use crate::anim::Animator;
    use crate::cx::RenderCx;
    use crate::gfx::BackendKind;
    use crate::layout::FakeMeasurer;
    use crate::{size, TextStyle, Tree};
    let heights: Arc<[f32]> = vec![100.0; 1000].into();
    let theme = Theme::dark();
    let mut anim = Animator::default();
    let mut tree: Tree<V> = Tree::default();
    let mut frame = |tree: &mut Tree<V>, anim: &mut Animator| {
        anim.begin();
        let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Default::default(), anim);
        cx.viewport = size(800.0, 600.0);
        (cx.scroll, cx.scroll_view, cx.scroll_xy) = tree.scroll_info();
        // Conteúdo real de 80 px numa linha declarada com 100.
        let lista = VirtualList::new("lista", heights.clone()).render(&mut cx, |i, _| div().id(("it", i)).h(80.0));
        anim.end();
        tree.rebuild(div().w(320.0).h(280.0).child(lista), &TextStyle::default(), size(800.0, 600.0), &mut FakeMeasurer);
    };
    frame(&mut tree, &mut anim);
    frame(&mut tree, &mut anim);
    for passo in 0..300 {
        let alvo = tree.scroll_offset("lista") + 9.0; tree.scroll_to("lista", alvo);
        frame(&mut tree, &mut anim);
        let off = tree.scroll_offset("lista");
        if passo == 299 { assert!(off > 1000.0, "rolou só {off}"); }
        let i = (off / 100.0) as usize + 2;
        let r = tree.rect(tree.find(("it", i)).expect("item do topo"));
        assert!((r.origin.y - (i as f32 * 100.0 - off)).abs() < 0.5, "passo {passo}: item {i} em {} esperado {}", r.origin.y, i as f32 * 100.0 - off);
    }
}

/// A roda do mouse (`Tree::wheel`, sem `on_wheel`) rola a `VirtualList` sob o ponteiro.
#[test]
fn roda_rola_a_lista_virtual() {
    use crate::anim::Animator;
    use crate::cx::RenderCx;
    use crate::gfx::BackendKind;
    use crate::layout::FakeMeasurer;
    use crate::{size, TextStyle, Tree};
    let heights: Arc<[f32]> = vec![36.0; 1000].into();
    let theme = Theme::dark();
    let mut anim = Animator::default();
    let mut tree: Tree<V> = Tree::default();
    let mut frame = |tree: &mut Tree<V>, anim: &mut Animator| {
        anim.begin();
        let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Default::default(), anim);
        cx.viewport = size(800.0, 600.0);
        (cx.scroll, cx.scroll_view, cx.scroll_xy) = tree.scroll_info();
        let lista = VirtualList::new("lista", heights.clone()).render(&mut cx, |i, _| div().id(("it", i)).h(36.0));
        let root = div().w(320.0).h(280.0).child(lista);
        anim.end();
        tree.rebuild(root, &TextStyle::default(), size(800.0, 600.0), &mut FakeMeasurer);
    };
    frame(&mut tree, &mut anim);
    frame(&mut tree, &mut anim);
    tree.mouse_move(crate::point(20.0, 20.0));
    let (mut v, mut cx) = (V::default(), EventCx::default());
    assert!(tree.wheel(0.0, -3.0, crate::Modifiers::default(), &mut v, &mut cx));
    assert!(tree.scroll_offset("lista") > 0.0, "a lista virtual rolou");
}
