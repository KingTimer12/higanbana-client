//! O que um elemento pede à pintura: transição de hover, entrada, laço e valores ligados.
use super::Signal;
use crate::anim::Transition;
use crate::element::{text, Element, ElementId};
use crate::geometry::Point;
use crate::style::Style;

/// De onde o elemento parte quando aparece (`Element::enter`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Enter {
    pub opacity: f32,
    pub translate: Point,
    pub scale: f32,
}

impl Enter {
    /// Só aparece (opacidade 0 → a do elemento).
    pub const fn fade() -> Self {
        Enter { opacity: 0.0, translate: Point { x: 0.0, y: 0.0 }, scale: 1.0 }
    }

    /// Aparece vindo de `(x, y)` px em relação ao lugar final.
    pub const fn from(x: f32, y: f32) -> Self {
        Enter { opacity: 0.0, translate: Point { x, y }, scale: 1.0 }
    }

    /// Aparece crescendo a partir de `scale`.
    pub const fn pop(scale: f32) -> Self {
        Enter { opacity: 0.0, translate: Point { x: 0.0, y: 0.0 }, scale }
    }

    /// Estilo com a entrada no progresso `t` (1 = no lugar).
    pub(crate) fn apply(&self, s: &mut Style, t: f32) {
        let left = 1.0 - t;
        s.opacity *= (self.opacity + (1.0 - self.opacity) * t).clamp(0.0, 1.0);
        s.translate.x += self.translate.x * left;
        s.translate.y += self.translate.y * left;
        s.scale *= self.scale + (1.0 - self.scale) * t;
    }
}

type StyleAt = Box<dyn Fn(Style, f32) -> Style>;

/// Valor ligado: a versão diz se é preciso reaplicar.
pub(crate) struct Bind {
    pub version: Box<dyn Fn() -> u64>,
    pub apply: BindTarget,
}

pub(crate) enum BindTarget {
    Style(Box<dyn Fn(Style) -> Style>),
    Text(Box<dyn Fn() -> String>),
}

/// Pedidos de um elemento e o estado deles entre pinturas (vai junto do nó).
#[derive(Default)]
pub(crate) struct Motion {
    pub hover: Option<Transition>,
    /// O hover vale enquanto o mouse está sobre o ancestral com este id.
    pub group: Option<ElementId>,
    pub enter: Option<(Enter, Transition)>,
    pub cycle: Option<(Transition, StyleAt)>,
    pub binds: Vec<Bind>,
    /// Mudanças de estilo entre renders chegam ao alvo com esta transição.
    pub ease: Option<Transition>,
    /// Estilo do elemento antes de qualquer movimento (guardado no primeiro passo).
    pub base: Option<Box<Style>>,
    /// Progresso do hover: 0 = estilo base, 1 = estilo de hover.
    pub hover_t: f32,
    /// Índice do ancestral `group` na árvore atual.
    pub group_node: Option<u32>,
    /// Soma das versões dos valores ligados já aplicadas.
    pub seen: u64,
    pub settled: bool,
}

impl Motion {
    pub fn versions(&self) -> u64 {
        self.binds.iter().map(|b| (b.version)()).sum()
    }

    /// Um valor ligado ou laço trocou a cor de texto herdada pelos filhos.
    pub fn recolors(&self, now: &Style) -> bool {
        self.base.as_ref().is_some_and(|b| b.text.color != now.text.color)
    }
}

/// Texto que segue um sinal sem reconstruir a view: `live_text(&self.time, |t| format_time(*t))`.
pub fn live_text<V, T: 'static>(signal: &Signal<T>, f: impl Fn(&T) -> String + 'static) -> Element<V> {
    let mut e = text(signal.with(&f));
    let (a, b) = (signal.clone(), signal.clone());
    let m = e.motion();
    m.seen = a.version();
    m.binds.push(Bind { version: Box::new(move || a.version()), apply: BindTarget::Text(Box::new(move || b.with(&f))) });
    e
}

impl<V> Element<V> {
    pub(crate) fn motion(&mut self) -> &mut Motion {
        self.motion.get_or_insert_with(Default::default)
    }

    /// O estilo de `.hover(..)` entra e sai com esta transição, só na pintura: a view não é
    /// reconstruída. Cores, opacidade, borda, raio, sombra, `translate`, `scale` e `zoom`
    /// interpolam. Dê um `.id(..)` para a transição sobreviver a reconstruções.
    pub fn hover_transition(mut self, t: Transition) -> Self {
        self.motion().hover = Some(t);
        self
    }

    /// O `.hover(..)` deste elemento passa a valer enquanto o mouse está sobre o ancestral
    /// `id` (ex.: o anel da capa acende com o card inteiro).
    pub fn hover_group(mut self, id: impl Into<ElementId>) -> Self {
        self.motion().group = Some(id.into());
        self
    }

    /// Anima a entrada, uma vez, quando o elemento aparece na árvore. Precisa de `.id(..)`;
    /// sair da árvore e voltar toca de novo.
    pub fn enter(mut self, from: Enter, t: Transition) -> Self {
        self.motion().enter = Some((from, t));
        self
    }

    /// Quando um render (ou sinal) muda opacidade, fundo, `translate`, `scale`, largura ou altura
    /// deste elemento, o valor novo chega aos poucos, sem reconstruir a view a cada quadro.
    /// Largura e altura só animam na mesma unidade e refazem o layout. Precisa de `.id(..)`.
    pub fn transition(mut self, t: Transition) -> Self {
        self.motion().ease = Some(t);
        self
    }

    /// Repete para sempre `f(estilo, progresso 0..1)`, só na pintura (spinners, pulsos). Fora
    /// da área visível não pede quadros; com movimento reduzido fica parado em 1.
    pub fn looping(mut self, t: Transition, f: impl Fn(Style, f32) -> Style + 'static) -> Self {
        self.motion().cycle = Some((t.repeat(crate::anim::Repeat::Forever), Box::new(f)));
        self
    }

    /// Liga o estilo a um sinal: `f(estilo do render, valor)` é reaplicada quando ele muda.
    /// Mudança só visual repinta; mudança de tamanho/margem refaz só o layout. Texto herdado
    /// pelos filhos: vale a cor (fonte e tamanho, só no render).
    pub fn bind<T: 'static>(mut self, signal: &Signal<T>, f: impl Fn(Style, &T) -> Style + 'static) -> Self {
        let (a, b) = (signal.clone(), signal.clone());
        self.motion().binds.push(Bind {
            version: Box::new(move || a.version()),
            apply: BindTarget::Style(Box::new(move |s| b.with(|v| f(s, v)))),
        });
        self
    }
}
