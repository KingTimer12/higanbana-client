//! Modelo do menu (árvore de `MenuItem`) e estado de navegação do [`ContextMenu`](super::ContextMenu):
//! teclado, hover com atraso de submenu e o triângulo de tolerância. Tudo puro,
//! testável sem árvore (pontos e instantes sintéticos).
use super::select_state::SelectState;
use crate::cx::{EventCx, TimerId};
use crate::element::Anchor;
use crate::geometry::{Point, Rect};
use crate::input::{Key, Keystroke};
use std::borrow::Cow;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Ação de um item escolhido.
pub(super) type Pick<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;

/// Atraso até o submenu abrir com o mouse parado no item.
pub const SUBMENU_DELAY: Duration = Duration::from_millis(150);
/// Quanto tempo o triângulo de tolerância segura o submenu aberto.
pub const SAFE_ZONE_TIMEOUT: Duration = Duration::from_millis(300);

/// Tipo do item.
pub enum MenuKind<V> {
    Action,
    /// Marca ✓ (liga/desliga).
    Check(bool),
    /// Ponto de escolha única dentro de um grupo.
    Radio(bool),
    Submenu(Vec<MenuItem<V>>),
    Separator,
}

/// Item de menu: rótulo, ícone, atalho, tipo, desabilitado e destrutivo.
pub struct MenuItem<V> {
    pub(super) label: Cow<'static, str>,
    pub(super) icon: Option<&'static str>,
    /// Texto pronto do atalho (`Kbd`).
    pub(super) shortcut: Option<String>,
    pub(super) kind: MenuKind<V>,
    pub(super) disabled: bool,
    pub(super) destructive: bool,
    pub(super) on_select: Option<Pick<V>>,
}

impl<V> MenuItem<V> {
    fn base(label: Cow<'static, str>, kind: MenuKind<V>, on_select: Option<Pick<V>>) -> Self {
        MenuItem { label, icon: None, shortcut: None, kind, disabled: false, destructive: false, on_select }
    }

    /// Item comum: roda `f` e fecha o menu.
    pub fn action(label: impl Into<Cow<'static, str>>, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        Self::base(label.into(), MenuKind::Action, Some(Rc::new(f)))
    }

    /// Item com ✓ quando `checked`.
    pub fn check(label: impl Into<Cow<'static, str>>, checked: bool, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        Self::base(label.into(), MenuKind::Check(checked), Some(Rc::new(f)))
    }

    /// Item de escolha única com ● quando `selected`.
    pub fn radio(label: impl Into<Cow<'static, str>>, selected: bool, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        Self::base(label.into(), MenuKind::Radio(selected), Some(Rc::new(f)))
    }

    /// Abre `items` ao lado (hover, → ou Enter).
    pub fn submenu(label: impl Into<Cow<'static, str>>, items: Vec<MenuItem<V>>) -> Self {
        Self::base(label.into(), MenuKind::Submenu(items), None)
    }

    /// Linha divisória (a navegação pula).
    pub fn separator() -> Self {
        Self::base(Cow::Borrowed(""), MenuKind::Separator, None)
    }

    /// Ícone Lucide à esquerda.
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    /// Atalho exibido à direita no formato do `Kbd` (`"ctrl-c"`). É só desenho: não liga a
    /// tecla. Ligue o mesmo comando com `App::bind` (ou `EventCx::bind`); para não repetir a
    /// combinação em dois lugares, guarde o `Keystroke` e use `.keystroke(&ks)` aqui.
    pub fn shortcut(mut self, stroke: &str) -> Self {
        self.shortcut = Some(crate::components::Kbd::label(stroke));
        self
    }

    /// Atalho a partir do mesmo `Keystroke` usado em `App::bind` (também só desenha).
    pub fn keystroke(mut self, ks: &Keystroke) -> Self {
        self.shortcut = Some(ks.display());
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    /// Texto na cor `destructive` (excluir, remover).
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Pode receber destaque e ser escolhido.
    pub(super) fn selectable(&self) -> bool {
        !self.disabled && !matches!(self.kind, MenuKind::Separator)
    }

    pub(super) fn children(&self) -> Option<&[MenuItem<V>]> {
        match &self.kind {
            MenuKind::Submenu(c) => Some(c),
            _ => None,
        }
    }
}

/// Triângulo de tolerância: do ponto onde o cursor saiu do item pai até os dois
/// cantos do lado próximo do submenu. Enquanto o cursor estiver dentro dele (e antes
/// de `SAFE_ZONE_TIMEOUT`), passar por outros itens não troca de submenu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SafeZone {
    pub exit: Point,
    pub top: Point,
    pub bottom: Point,
    pub since: Instant,
}

impl SafeZone {
    /// Zona a partir da saída `exit` e da caixa do submenu (lado mais perto da saída).
    pub fn new(exit: Point, submenu: Rect, since: Instant) -> Self {
        let x = if submenu.origin.x >= exit.x { submenu.origin.x } else { submenu.origin.x + submenu.size.width };
        let top = Point { x, y: submenu.origin.y };
        let bottom = Point { x, y: submenu.origin.y + submenu.size.height };
        SafeZone { exit, top, bottom, since }
    }

    pub fn contains(&self, p: Point, now: Instant) -> bool {
        now.saturating_duration_since(self.since) < SAFE_ZONE_TIMEOUT && in_triangle(p, self.exit, self.top, self.bottom)
    }
}

/// `p` dentro (ou na borda) do triângulo `a b c`.
pub(super) fn in_triangle(p: Point, a: Point, b: Point, c: Point) -> bool {
    let cross = |o: Point, u: Point, w: Point| (u.x - o.x) * (w.y - o.y) - (u.y - o.y) * (w.x - o.x);
    let (d1, d2, d3) = (cross(a, b, p), cross(b, c, p), cross(c, a, p));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

/// Sobre o que o menu abriu (ver `ContextMenu::items_for`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MenuTarget {
    /// O ponto do clique (`None` num menu preso a um elemento, com `open_with`).
    pub point: Option<Point>,
    /// A chave dada a `MenuState::open_for` (um `NodeId`, um `TabId`, um índice de linha).
    pub key: Option<u64>,
}

/// Estado do menu guardado na view.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuState {
    /// Onde o menu raiz está preso; `None` = fechado.
    pub open: Option<Anchor>,
    /// Índices dos itens com submenu aberto, da raiz para dentro.
    pub path: Vec<usize>,
    /// Item destacado no nível mais fundo (`path.len()`).
    pub highlighted: Option<usize>,
    /// Zona de tolerância do submenu aberto pelo mouse.
    pub(super) safe: Option<SafeZone>,
    /// Hover adiado pela zona: `(nível, item)` aplicado quando ela expira.
    pub(super) pending: Option<(usize, usize)>,
    /// Timer de abrir submenu ou de expirar a zona.
    pub(super) timer: Option<TimerId>,
    target: MenuTarget,
}

/// O que uma tecla fez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum MenuOutcome {
    Ignored,
    Changed,
    /// Item folha escolhido (caminho completo); o menu já fechou.
    Activate(Vec<usize>),
    Closed,
}

/// O que um movimento do mouse sobre um item fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HoverOutcome {
    Unchanged,
    Changed,
    /// Dentro do triângulo: troca adiada (agendar a expiração).
    Deferred,
    /// Destacou um submenu: abrir `(nível, item)` depois de `SUBMENU_DELAY`.
    OpenLater(usize, usize),
}

impl MenuState {
    /// Abre o menu de contexto no ponto `p` (canto superior esquerdo).
    pub fn open_at(&mut self, p: Point) {
        self.open_with(Anchor::at(p));
        self.target.point = Some(p);
    }

    /// `open_at` guardando sobre o que o menu abriu; `ContextMenu::items_for` recebe a chave
    /// de volta, então o app não precisa guardar o alvo à parte.
    pub fn open_for(&mut self, p: Point, key: u64) {
        self.open_at(p);
        self.target.key = Some(key);
    }

    /// Sobre o que o menu está aberto (vazio com ele fechado).
    pub fn target(&self) -> MenuTarget {
        self.target
    }

    /// Abre preso a `anchor`, sem destaque.
    pub fn open_with(&mut self, anchor: Anchor) {
        *self = MenuState { open: Some(anchor), timer: self.timer, ..MenuState::default() };
    }

    /// Fecha tudo (raiz e submenus).
    pub fn close(&mut self) {
        *self = MenuState { timer: self.timer, ..MenuState::default() };
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Itens do nível `level` (0 = raiz), seguindo `path`.
    pub(super) fn level<'a, V>(&self, items: &'a [MenuItem<V>], level: usize) -> &'a [MenuItem<V>] {
        let mut cur = items;
        for &i in &self.path[..level.min(self.path.len())] {
            match cur.get(i).and_then(|it| it.children()) {
                Some(c) => cur = c,
                None => return &[],
            }
        }
        cur
    }

    /// Item no caminho completo `path`.
    pub(super) fn item_at<'a, V>(items: &'a [MenuItem<V>], path: &[usize]) -> Option<&'a MenuItem<V>> {
        let (&last, parents) = path.split_last()?;
        let mut cur = items;
        for &i in parents {
            cur = cur.get(i)?.children()?;
        }
        cur.get(last)
    }

    /// Próximo item selecionável a partir de `from` no sentido `down`, dando a volta.
    fn step<V>(list: &[MenuItem<V>], from: Option<usize>, down: bool) -> Option<usize> {
        let n = list.len();
        if n == 0 {
            return None;
        }
        let start = match (from, down) {
            (Some(i), true) => i + 1,
            (Some(i), false) => i + n - 1,
            (None, true) => 0,
            (None, false) => n - 1,
        };
        (0..n).map(|k| if down { (start + k) % n } else { (start + n - k) % n }).find(|&i| list[i].selectable())
    }

    /// Abre o submenu do item destacado (teclado), destacando o primeiro filho.
    fn enter<V>(&mut self, items: &[MenuItem<V>]) -> bool {
        let depth = self.path.len();
        let Some(h) = self.highlighted else { return false };
        let Some(it) = self.level(items, depth).get(h) else { return false };
        let Some(children) = it.children().filter(|_| it.selectable()) else { return false };
        self.path.push(h);
        self.highlighted = Self::step(children, None, true);
        self.safe = None;
        self.pending = None;
        true
    }

    /// Teclado com o menu aberto.
    pub(super) fn key<V>(&mut self, key: Key, items: &[MenuItem<V>]) -> MenuOutcome {
        if !self.is_open() {
            return MenuOutcome::Ignored;
        }
        let depth = self.path.len();
        let list = self.level(items, depth);
        match key {
            Key::Down | Key::Up => self.highlighted = Self::step(list, self.highlighted, key == Key::Down),
            Key::Home => self.highlighted = Self::step(list, None, true),
            Key::End => self.highlighted = Self::step(list, None, false),
            Key::Right => {
                if !self.enter(items) {
                    return MenuOutcome::Ignored;
                }
            }
            Key::Left => match self.path.pop() {
                Some(p) => {
                    self.highlighted = Some(p);
                    self.safe = None;
                    self.pending = None;
                }
                None => return MenuOutcome::Ignored,
            },
            Key::Enter | Key::Space => {
                let Some(h) = self.highlighted else { return MenuOutcome::Ignored };
                let Some(it) = list.get(h).filter(|it| it.selectable()) else { return MenuOutcome::Ignored };
                if it.children().is_some() {
                    self.enter(items);
                    return MenuOutcome::Changed;
                }
                let mut path = self.path.clone();
                path.push(h);
                self.close();
                return MenuOutcome::Activate(path);
            }
            Key::Escape | Key::Tab => {
                self.close();
                return MenuOutcome::Closed;
            }
            _ => return MenuOutcome::Ignored,
        }
        MenuOutcome::Changed
    }

    /// Type-ahead no nível mais fundo: destaca o próximo item que começa com `c`
    /// (reusa `SelectState::type_ahead`; separadores e desabilitados não casam).
    pub(super) fn type_ahead<V>(&mut self, c: char, items: &[MenuItem<V>]) -> bool {
        if !self.is_open() {
            return false;
        }
        let list = self.level(items, self.path.len());
        let mut sel = match self.highlighted {
            Some(h) => SelectState { open: true, selected: None, highlighted: h },
            None => SelectState::default(),
        };
        let hit = sel.type_ahead(c, list.iter().map(|it| if it.selectable() { it.label.as_ref() } else { "" }));
        if hit {
            self.highlighted = Some(sel.highlighted);
        }
        hit
    }

    /// Cursor em `p` sobre o item `i` do nível `level`. `submenu` é a caixa do
    /// submenu aberto a partir deste nível (se houver), para o triângulo.
    pub(super) fn pointer<V>(&mut self, level: usize, i: usize, p: Point, now: Instant, submenu: Option<Rect>, items: &[MenuItem<V>]) -> HoverOutcome {
        if level < self.path.len() {
            if self.path[level] == i {
                // No próprio item pai: a zona parte daqui e conta o tempo a partir daqui.
                self.safe = submenu.map(|r| SafeZone::new(p, r, now));
                self.pending = None;
                if self.path.len() > level + 1 {
                    self.path.truncate(level + 1);
                    self.highlighted = None;
                    return HoverOutcome::Changed;
                }
                return HoverOutcome::Unchanged;
            }
            if self.safe.is_some_and(|z| z.contains(p, now)) {
                self.pending = Some((level, i));
                return HoverOutcome::Deferred;
            }
        }
        self.switch(level, i, items)
    }

    /// Destaca `i` no nível `level`, fechando submenus abaixo dele.
    fn switch<V>(&mut self, level: usize, i: usize, items: &[MenuItem<V>]) -> HoverOutcome {
        self.safe = None;
        self.pending = None;
        let it = self.level(items, level).get(i);
        let target = it.filter(|it| it.selectable()).map(|_| i);
        let changed = self.path.len() != level || self.highlighted != target;
        self.path.truncate(level);
        self.highlighted = target;
        match it {
            Some(it) if it.selectable() && it.children().is_some() && changed => HoverOutcome::OpenLater(level, i),
            _ if changed => HoverOutcome::Changed,
            _ => HoverOutcome::Unchanged,
        }
    }

    /// Fim do atraso de hover: abre o submenu de `i` se ele continua destacado em `level`.
    pub(super) fn open_submenu(&mut self, level: usize, i: usize) -> bool {
        if !self.is_open() || self.path.len() != level || self.highlighted != Some(i) {
            return false;
        }
        self.path.push(i);
        self.highlighted = None;
        true
    }

    /// A zona expirou (timer de `SAFE_ZONE_TIMEOUT`): aplica o hover adiado.
    pub(super) fn expire<V>(&mut self, items: &[MenuItem<V>]) -> Option<HoverOutcome> {
        self.safe = None;
        let (level, i) = self.pending.take()?;
        if level > self.path.len() {
            return None;
        }
        Some(self.switch(level, i, items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point;

    type It = MenuItem<()>;

    fn act(l: &'static str) -> It {
        MenuItem::action(l, |_, _| {})
    }

    /// Recortar, Copiar, —, Colar (desabilitado), Mais ▸ [Duplicar, Excluir], Arquivar
    fn menu() -> Vec<It> {
        vec![
            act("Recortar"),
            act("Copiar"),
            MenuItem::separator(),
            act("Colar").disabled(true),
            MenuItem::submenu("Mais", vec![act("Duplicar"), MenuItem::separator(), act("Excluir").destructive()]),
            act("Arquivar"),
        ]
    }

    fn open() -> MenuState {
        let mut s = MenuState::default();
        s.open_at(point(10.0, 10.0));
        s
    }

    #[test]
    fn down_up_skip_separator_and_disabled_and_wrap() {
        let (items, mut s) = (menu(), open());
        let mut seen = Vec::new();
        for _ in 0..5 {
            s.key(Key::Down, &items);
            seen.push(s.highlighted.unwrap());
        }
        assert_eq!(seen, [0, 1, 4, 5, 0]);
        s.key(Key::Up, &items);
        assert_eq!(s.highlighted, Some(5), "volta pelo fim");
        s.key(Key::Up, &items);
        s.key(Key::Up, &items);
        assert_eq!(s.highlighted, Some(1), "pula Colar e o separador subindo");
        s.key(Key::End, &items);
        assert_eq!(s.highlighted, Some(5));
        s.key(Key::Home, &items);
        assert_eq!(s.highlighted, Some(0));
    }

    #[test]
    fn up_from_nothing_goes_to_last() {
        let (items, mut s) = (menu(), open());
        s.key(Key::Up, &items);
        assert_eq!(s.highlighted, Some(5));
    }

    #[test]
    fn right_opens_left_closes_submenu() {
        let (items, mut s) = (menu(), open());
        s.highlighted = Some(1);
        assert_eq!(s.key(Key::Right, &items), MenuOutcome::Ignored, "item sem submenu");
        s.highlighted = Some(4);
        assert_eq!(s.key(Key::Right, &items), MenuOutcome::Changed);
        assert_eq!((s.path.clone(), s.highlighted), (vec![4], Some(0)));
        s.key(Key::Down, &items);
        assert_eq!(s.highlighted, Some(2), "pula o separador do submenu");
        assert_eq!(s.key(Key::Left, &items), MenuOutcome::Changed);
        assert_eq!((s.path.clone(), s.highlighted), (vec![], Some(4)), "volta ao pai destacado");
        assert_eq!(s.key(Key::Left, &items), MenuOutcome::Ignored, "na raiz não faz nada");
    }

    #[test]
    fn enter_opens_submenu_or_activates_leaf() {
        let (items, mut s) = (menu(), open());
        assert_eq!(s.key(Key::Enter, &items), MenuOutcome::Ignored, "nada destacado");
        s.highlighted = Some(4);
        assert_eq!(s.key(Key::Enter, &items), MenuOutcome::Changed);
        assert_eq!(s.path, vec![4]);
        s.key(Key::End, &items);
        assert_eq!(s.key(Key::Enter, &items), MenuOutcome::Activate(vec![4, 2]));
        assert!(!s.is_open() && s.path.is_empty(), "fecha tudo ao escolher");
        assert_eq!(MenuState::item_at(&items, &[4, 2]).map(|i| i.label.as_ref()), Some("Excluir"));
    }

    #[test]
    fn enter_on_disabled_is_ignored() {
        let (items, mut s) = (menu(), open());
        s.highlighted = Some(3);
        assert_eq!(s.key(Key::Enter, &items), MenuOutcome::Ignored);
        assert!(s.is_open());
    }

    #[test]
    fn escape_closes_everything() {
        let (items, mut s) = (menu(), open());
        s.highlighted = Some(4);
        s.key(Key::Right, &items);
        assert_eq!(s.key(Key::Escape, &items), MenuOutcome::Closed);
        assert_eq!(s, MenuState::default());
        assert_eq!(s.key(Key::Down, &items), MenuOutcome::Ignored, "fechado ignora");
    }

    #[test]
    fn type_ahead_cycles_and_skips_disabled() {
        let (items, mut s) = (menu(), open());
        assert!(s.type_ahead('a', &items));
        assert_eq!(s.highlighted, Some(5), "Arquivar");
        assert!(s.type_ahead('C', &items));
        assert_eq!(s.highlighted, Some(1), "Copiar; Colar está desabilitado");
        assert!(s.type_ahead('c', &items));
        assert_eq!(s.highlighted, Some(1), "único habilitado com c");
        assert!(!s.type_ahead('z', &items));
        assert_eq!(s.highlighted, Some(1));
        s.highlighted = Some(4);
        s.key(Key::Right, &items);
        assert!(s.type_ahead('e', &items));
        assert_eq!(s.highlighted, Some(2), "no submenu: Excluir");
    }

    #[test]
    fn hover_highlights_and_schedules_submenu() {
        let (items, mut s) = (menu(), open());
        let now = Instant::now();
        assert_eq!(s.pointer(0, 1, point(0.0, 0.0), now, None, &items), HoverOutcome::Changed);
        assert_eq!(s.pointer(0, 1, point(1.0, 0.0), now, None, &items), HoverOutcome::Unchanged);
        assert_eq!(s.pointer(0, 2, point(1.0, 0.0), now, None, &items), HoverOutcome::Changed);
        assert_eq!(s.highlighted, None, "separador não destaca");
        assert_eq!(s.pointer(0, 4, point(1.0, 0.0), now, None, &items), HoverOutcome::OpenLater(0, 4));
        assert!(s.open_submenu(0, 4));
        assert_eq!((s.path.clone(), s.highlighted), (vec![4], None));
        assert!(!s.open_submenu(0, 4), "já aberto");
    }

    #[test]
    fn stale_submenu_timer_does_nothing() {
        let (items, mut s) = (menu(), open());
        let now = Instant::now();
        s.pointer(0, 4, point(0.0, 0.0), now, None, &items);
        s.pointer(0, 5, point(0.0, 0.0), now, None, &items);
        assert!(!s.open_submenu(0, 4), "o mouse saiu antes do atraso");
        assert!(s.path.is_empty());
    }

    #[test]
    fn triangle_geometry() {
        let (a, b, c) = (point(0.0, 50.0), point(100.0, 0.0), point(100.0, 200.0));
        assert!(in_triangle(point(50.0, 50.0), a, b, c));
        assert!(in_triangle(a, a, b, c), "vértice conta");
        assert!(!in_triangle(point(50.0, 0.0), a, b, c));
        assert!(!in_triangle(point(-1.0, 50.0), a, b, c));
        assert!(!in_triangle(point(101.0, 100.0), a, b, c));
    }

    #[test]
    fn safe_zone_uses_near_side_and_times_out() {
        let t0 = Instant::now();
        let sub = Rect::new(200.0, 40.0, 150.0, 120.0);
        let z = SafeZone::new(point(190.0, 60.0), sub, t0);
        assert_eq!((z.top, z.bottom), (point(200.0, 40.0), point(200.0, 160.0)));
        assert!(z.contains(point(198.0, 120.0), t0));
        assert!(z.contains(point(198.0, 120.0), t0 + Duration::from_millis(299)));
        assert!(!z.contains(point(198.0, 120.0), t0 + SAFE_ZONE_TIMEOUT), "expira em 300 ms");
        assert!(!z.contains(point(150.0, 120.0), t0), "fora do triângulo");
        // Submenu virado para a esquerda: usa a borda direita.
        let z = SafeZone::new(point(190.0, 60.0), Rect::new(20.0, 40.0, 150.0, 120.0), t0);
        assert_eq!(z.top.x, 170.0);
    }

    #[test]
    fn triangle_defers_switch_then_expires() {
        let (items, mut s) = (menu(), open());
        let t0 = Instant::now();
        // Item "Mais" (4) com submenu aberto à direita: x 200..350, y 80..200.
        let sub = Rect::new(200.0, 80.0, 150.0, 120.0);
        s.pointer(0, 4, point(180.0, 100.0), t0, None, &items);
        s.open_submenu(0, 4);
        assert_eq!(s.pointer(0, 4, point(190.0, 100.0), t0, Some(sub), &items), HoverOutcome::Unchanged);
        // Diagonal até o submenu passando por "Arquivar" (5): dentro do triângulo.
        let p = point(196.0, 130.0);
        assert_eq!(s.pointer(0, 5, p, t0 + Duration::from_millis(50), Some(sub), &items), HoverOutcome::Deferred);
        assert_eq!(s.path, vec![4], "submenu continua aberto");
        assert_eq!(s.expire(&items), Some(HoverOutcome::Changed));
        assert_eq!((s.path.clone(), s.highlighted), (vec![], Some(5)), "expirou: troca");
    }

    #[test]
    fn leaving_triangle_switches_now() {
        let (items, mut s) = (menu(), open());
        let t0 = Instant::now();
        let sub = Rect::new(200.0, 80.0, 150.0, 120.0);
        s.pointer(0, 4, point(180.0, 100.0), t0, None, &items);
        s.open_submenu(0, 4);
        s.pointer(0, 4, point(190.0, 100.0), t0, Some(sub), &items);
        // Para baixo e para a esquerda: fora do triângulo.
        assert_eq!(s.pointer(0, 5, point(120.0, 130.0), t0, Some(sub), &items), HoverOutcome::Changed);
        assert!(s.path.is_empty());
        // Também troca dentro do triângulo depois do tempo limite.
        s.pointer(0, 4, point(180.0, 100.0), t0, None, &items);
        s.open_submenu(0, 4);
        s.pointer(0, 4, point(190.0, 100.0), t0, Some(sub), &items);
        assert_eq!(s.pointer(0, 5, point(196.0, 130.0), t0 + SAFE_ZONE_TIMEOUT, Some(sub), &items), HoverOutcome::Changed);
    }

    #[test]
    fn entering_submenu_clears_zone() {
        let (items, mut s) = (menu(), open());
        let t0 = Instant::now();
        s.pointer(0, 4, point(180.0, 100.0), t0, None, &items);
        s.open_submenu(0, 4);
        s.pointer(0, 4, point(190.0, 100.0), t0, Some(Rect::new(200.0, 80.0, 150.0, 120.0)), &items);
        assert_eq!(s.pointer(1, 0, point(210.0, 90.0), t0, None, &items), HoverOutcome::Changed);
        assert_eq!((s.path.clone(), s.highlighted, s.safe), (vec![4], Some(0), None));
        assert_eq!(s.expire(&items), None, "nada pendente");
    }

    #[test]
    fn level_and_item_at_follow_path() {
        let (items, mut s) = (menu(), open());
        assert_eq!(s.level(&items, 0).len(), 6);
        s.path = vec![4];
        assert_eq!(s.level(&items, 1).len(), 3);
        assert!(MenuState::item_at(&items, &[]).is_none());
        assert!(MenuState::item_at(&items, &[1, 0]).is_none(), "Copiar não tem filhos");
    }
}
