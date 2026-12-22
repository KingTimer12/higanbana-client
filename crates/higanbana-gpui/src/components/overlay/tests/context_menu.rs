//! ContextMenu e DropdownMenu: abrir no botão direito, teclado, type-ahead, submenu
//! (teclado e hover com atraso), triângulo de tolerância e dismiss em cascata.
use super::{center, click, key, Harness};
use crate::components::{Component, ContextMenu, DropdownMenu, MenuItem, MenuState, MenuTarget};
use crate::prelude::*;
use crate::{point, Modifiers, MouseButton, Point, Tree};

#[derive(Default)]
struct V {
    m: MenuState,
    log: Vec<&'static str>,
}

const ID: &str = "ctx";

fn items() -> Vec<MenuItem<V>> {
    vec![
        MenuItem::action("Novo", |v: &mut V, _| v.log.push("novo")).shortcut("ctrl-n"),
        MenuItem::action("Abrir", |v: &mut V, _| v.log.push("abrir")),
        MenuItem::separator(),
        MenuItem::action("Colar", |v: &mut V, _| v.log.push("colar")).disabled(true),
        MenuItem::submenu(
            "Compartilhar",
            vec![MenuItem::action("E-mail", |v: &mut V, _| v.log.push("email")), MenuItem::action("Link", |v: &mut V, _| v.log.push("link"))],
        ),
        MenuItem::action("Excluir", |v: &mut V, _| v.log.push("excluir")).destructive(),
    ]
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    h.frame(t, |cx| {
        let area = div().id("area").w(300.0).h(300.0);
        let menu = ContextMenu::new(ID, &v.m, |v: &mut V| &mut v.m).target(area).items(items()).render(cx);
        div().size_full().child(menu)
    });
}

#[test]
fn itens_por_alvo_so_sao_montados_com_o_menu_aberto() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    let calls = std::cell::RefCell::new(Vec::new());
    let mut show = |t: &mut Tree<V>, v: &V| {
        h.frame(t, |cx| {
            let m = ContextMenu::new(ID, &v.m, |v: &mut V| &mut v.m).items_for(|at| {
                calls.borrow_mut().push(at);
                match at.key {
                    Some(7) => vec![MenuItem::action("Sete", |v: &mut V, _| v.log.push("sete"))],
                    _ => Vec::new(),
                }
            });
            div().size_full().child(m.render(cx))
        })
    };
    show(&mut t, &v);
    assert!(calls.borrow().is_empty(), "fechado não monta");
    v.m.open_for(point(50.0, 60.0), 7);
    show(&mut t, &v);
    assert_eq!(calls.borrow().last(), Some(&MenuTarget { point: Some(point(50.0, 60.0)), key: Some(7) }));
    press(&mut t, &mut v, &[Key::Down, Key::Enter]);
    assert_eq!(v.log, ["sete"]);
    assert_eq!(v.m.target(), MenuTarget::default(), "fechar esquece o alvo");
    // Alvo sem itens: nada na tela e o estado fecha.
    v.m.open_for(point(50.0, 60.0), 8);
    show(&mut t, &v);
    assert_eq!(t.overlay_count(), 0);
    for f in t.take_visible() {
        f(&mut v, &mut EventCx::default());
    }
    assert!(!v.m.is_open());
}

fn item(level: usize, i: usize) -> crate::ElementId {
    ContextMenu::<V>::item_id(ID, level, i)
}

fn right_click(t: &mut Tree<V>, v: &mut V, p: Point) {
    let mut cx = EventCx::default();
    t.mouse_down(p, MouseButton::Right, Modifiers::default(), v, &mut cx);
    t.mouse_up(p, MouseButton::Right, Modifiers::default(), v, &mut cx);
}

/// Abre no ponto (100, 100) e renderiza.
fn opened() -> (Harness, Tree<V>, V) {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    right_click(&mut t, &mut v, point(100.0, 100.0));
    frame(&mut h, &mut t, &v);
    (h, t, v)
}

fn press(t: &mut Tree<V>, v: &mut V, keys: &[Key]) {
    let mut cx = EventCx::default();
    for &k in keys {
        t.key_down(&key(k), v, &mut cx);
    }
}

fn mv(h: &mut Harness, t: &mut Tree<V>, v: &mut V, p: Point) {
    let mut cx = EventCx::default();
    t.pointer_move(p, Modifiers::default(), v, &mut cx);
    h.absorb(&mut cx);
}

fn hover(h: &mut Harness, t: &mut Tree<V>, v: &mut V, id: crate::ElementId) {
    let p = center(t, id);
    mv(h, t, v, p);
}

#[test]
fn right_click_opens_at_pointer_with_focus() {
    let (_, t, v) = opened();
    assert!(v.m.is_open());
    assert_eq!(t.overlay_count(), 1);
    let r = t.rect(t.find(ContextMenu::<V>::panel_id(ID, 0)).unwrap());
    // Escala 0,96 a partir do centro no primeiro quadro: o canto fica perto do cursor.
    assert!((r.origin.x - 100.0).abs() < 12.0 && (r.origin.y - 100.0).abs() < 12.0, "{r:?}");
    assert_eq!(t.focused(), Some(ContextMenu::<V>::panel_id(ID, 0)));
}

#[test]
fn left_click_does_not_open() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    click(&mut t, &mut v, point(100.0, 100.0));
    assert!(!v.m.is_open());
}

#[test]
fn keyboard_navigation_and_activate() {
    let (mut h, mut t, mut v) = opened();
    press(&mut t, &mut v, &[Key::Down, Key::Down, Key::Down]);
    assert_eq!(v.m.highlighted, Some(4), "pula separador e Colar desabilitado");
    press(&mut t, &mut v, &[Key::Down, Key::Down]);
    assert_eq!(v.m.highlighted, Some(0), "dá a volta");
    frame(&mut h, &mut t, &v);
    press(&mut t, &mut v, &[Key::Down, Key::Enter]);
    assert_eq!(v.log, ["abrir"]);
    assert!(!v.m.is_open());
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 0);
}

#[test]
fn type_ahead_highlights() {
    let (_, mut t, mut v) = opened();
    let mut cx = EventCx::default();
    assert!(t.char_input('e', &mut v, &mut cx));
    assert_eq!(v.m.highlighted, Some(5));
    assert!(t.char_input('c', &mut v, &mut cx));
    assert_eq!(v.m.highlighted, Some(4), "Compartilhar; Colar está desabilitado");
}

#[test]
fn submenu_by_keyboard() {
    let (mut h, mut t, mut v) = opened();
    let mut cx = EventCx::default();
    t.char_input('c', &mut v, &mut cx);
    press(&mut t, &mut v, &[Key::Right]);
    assert_eq!((v.m.path.clone(), v.m.highlighted), (vec![4], Some(0)));
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 2);
    let (parent, child) = (t.rect(t.find(item(0, 4)).unwrap()), t.rect(t.find(item(1, 0)).unwrap()));
    assert!(child.origin.x >= parent.origin.x + parent.size.width, "submenu à direita");
    assert!((child.origin.y - parent.origin.y).abs() < 4.0, "alinhado ao pai");
    press(&mut t, &mut v, &[Key::Left]);
    assert_eq!((v.m.path.clone(), v.m.highlighted), (vec![], Some(4)));
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 1);
    press(&mut t, &mut v, &[Key::Enter, Key::Down, Key::Enter]);
    assert_eq!(v.log, ["link"]);
    assert!(!v.m.is_open());
}

#[test]
fn hover_opens_submenu_after_delay_and_click_leaf() {
    let (mut h, mut t, mut v) = opened();
    hover(&mut h, &mut t, &mut v, item(0, 4));
    assert_eq!(v.m.highlighted, Some(4));
    assert!(v.m.path.is_empty());
    h.advance(100);
    assert!(h.timers.fire_due(h.now, &mut v).is_none(), "antes de 150 ms");
    h.advance(60);
    assert!(h.timers.fire_due(h.now, &mut v).unwrap().is_notified());
    assert_eq!(v.m.path, vec![4]);
    frame(&mut h, &mut t, &v);
    let p = center(&t, item(1, 0));
    click(&mut t, &mut v, p);
    assert_eq!(v.log, ["email"]);
    assert!(!v.m.is_open());
}

#[test]
fn hover_away_cancels_submenu_timer() {
    let (mut h, mut t, mut v) = opened();
    hover(&mut h, &mut t, &mut v, item(0, 4));
    hover(&mut h, &mut t, &mut v, item(0, 1));
    assert!(h.timers.is_empty(), "timer cancelado");
    assert!(v.m.path.is_empty());
}

#[test]
fn safe_triangle_keeps_submenu_on_diagonal() {
    let (mut h, mut t, mut v) = opened();
    hover(&mut h, &mut t, &mut v, item(0, 4));
    h.advance(160);
    h.timers.fire_due(h.now, &mut v);
    frame(&mut h, &mut t, &v);
    frame(&mut h, &mut t, &v); // caixa do submenu já conhecida
    let parent = t.rect(t.find(item(0, 4)).unwrap());
    let sub = t.rect(t.find(ContextMenu::<V>::panel_id(ID, 1)).unwrap());
    // Sai do meio do item pai e desce na diagonal sobre "Excluir", rumo ao submenu.
    let exit = point(parent.origin.x + parent.size.width * 0.6, parent.origin.y + parent.size.height / 2.0);
    mv(&mut h, &mut t, &mut v, exit);
    let below = t.rect(t.find(item(0, 5)).unwrap());
    let p = point(below.origin.x + below.size.width - 5.0, below.origin.y + 4.0);
    assert!(p.x < sub.origin.x);
    mv(&mut h, &mut t, &mut v, p);
    assert_eq!(v.m.path, vec![4], "dentro do triângulo o submenu fica");
    assert_eq!(h.timers.len(), 1, "expiração agendada");
    h.advance(300);
    assert!(h.timers.fire_due(h.now, &mut v).unwrap().is_notified());
    assert_eq!((v.m.path.clone(), v.m.highlighted), (vec![], Some(5)), "parado: troca");
}

#[test]
fn leaving_triangle_switches_immediately() {
    let (mut h, mut t, mut v) = opened();
    hover(&mut h, &mut t, &mut v, item(0, 4));
    h.advance(160);
    h.timers.fire_due(h.now, &mut v);
    frame(&mut h, &mut t, &v);
    frame(&mut h, &mut t, &v);
    let parent = t.rect(t.find(item(0, 4)).unwrap());
    mv(&mut h, &mut t, &mut v, point(parent.origin.x + parent.size.width - 2.0, parent.origin.y + parent.size.height / 2.0));
    // Para trás (esquerda) sobre "Abrir": fora do triângulo.
    let y = t.rect(t.find(item(0, 1)).unwrap()).origin.y + 4.0;
    mv(&mut h, &mut t, &mut v, point(parent.origin.x + 10.0, y));
    assert_eq!((v.m.path.clone(), v.m.highlighted), (vec![], Some(1)));
}

#[test]
fn cascade_dismiss() {
    let (mut h, mut t, mut v) = opened();
    press(&mut t, &mut v, &[Key::End, Key::Up, Key::Right]);
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 2);
    // Clique no submenu (fora do painel raiz) não dispensa nada: mesmo grupo.
    let mut cx = EventCx::default();
    let p = center(&t, item(1, 1));
    t.mouse_down(p, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    assert!(v.m.is_open(), "grupo conta como dentro");
    t.mouse_up(p, MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
    assert_eq!(v.log, ["link"]);
    // De novo, agora clicando fora de tudo: fecha raiz e submenu.
    v.m.open_at(point(100.0, 100.0));
    v.m.highlighted = Some(4);
    press(&mut t, &mut v, &[]);
    frame(&mut h, &mut t, &v);
    t.focus(ContextMenu::<V>::panel_id(ID, 0));
    press(&mut t, &mut v, &[Key::Right]);
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 2);
    click(&mut t, &mut v, point(700.0, 500.0));
    assert!(!v.m.is_open() && v.m.path.is_empty());
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 0);
}

#[test]
fn escape_closes_all_levels() {
    let (mut h, mut t, mut v) = opened();
    press(&mut t, &mut v, &[Key::End, Key::Up, Key::Right]);
    frame(&mut h, &mut t, &v);
    press(&mut t, &mut v, &[Key::Escape]);
    assert_eq!(v.m, MenuState::default());
}

#[derive(Default)]
struct D {
    m: MenuState,
    picked: Option<usize>,
}

fn dropdown(h: &mut Harness, t: &mut Tree<D>, v: &D) {
    h.frame(t, |cx| {
        let mut menu = DropdownMenu::new("dd", &v.m, |v: &mut D| &mut v.m, div().w(80.0).h(24.0));
        for (i, l) in ["Nome", "Ano", "Nota"].into_iter().enumerate() {
            menu = menu.item(MenuItem::radio(l, v.picked == Some(i), move |v: &mut D, _| v.picked = Some(i)));
        }
        div().size_full().p(20.0).items_start().child(menu.render(cx))
    });
}

#[test]
fn dropdown_opens_below_trigger_and_picks_by_keyboard() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), D::default());
    dropdown(&mut h, &mut t, &v);
    t.focus("dd");
    let mut cx = EventCx::default();
    t.key_down(&key(Key::Down), &mut v, &mut cx);
    assert_eq!((v.m.is_open(), v.m.highlighted), (true, Some(0)));
    dropdown(&mut h, &mut t, &v);
    let (trig, first) = (t.rect(t.find("dd").unwrap()), t.rect(t.find(DropdownMenu::<D>::item_id("dd", 0)).unwrap()));
    assert!(first.origin.y > trig.origin.y + trig.size.height - 2.0, "abaixo do gatilho");
    t.key_down(&key(Key::Down), &mut v, &mut cx);
    t.key_down(&key(Key::Enter), &mut v, &mut cx);
    assert_eq!((v.m.is_open(), v.picked), (false, Some(1)));
    dropdown(&mut h, &mut t, &v);
    assert!(t.find(ContextMenu::<D>::mark_id("dd", 0, 1)).is_none(), "fechado");
    let p = center(&t, "dd");
    click(&mut t, &mut v, p);
    dropdown(&mut h, &mut t, &v);
    assert!(t.find(ContextMenu::<D>::mark_id("dd", 0, 1)).is_some(), "● no escolhido");
    click(&mut t, &mut v, p);
    assert!(!v.m.is_open(), "clique no gatilho alterna");
}
