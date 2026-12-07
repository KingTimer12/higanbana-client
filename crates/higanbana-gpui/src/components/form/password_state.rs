//! Estado do `PasswordInput`: buffer secreto, revelar, Caps Lock, tremida e força.
//!
//! A lógica fica pura aqui (testável sem árvore); o componente só lê e desenha.
use crate::components::overlay::TooltipState;
use crate::cx::EventCx;
use crate::text_input::TextInputState;
use std::cell::Cell;
use std::time::{Duration, Instant};

/// Duração da tremida de erro.
pub const SHAKE_DURATION: Duration = Duration::from_millis(500);
/// Amplitude inicial da tremida (px).
const SHAKE_AMPLITUDE: f32 = 8.0;
/// Frequência angular (rad/s) e amortecimento (1/s) do spring da tremida.
const SHAKE_OMEGA: f32 = 2.0 * std::f32::consts::PI * 9.0;
const SHAKE_DECAY: f32 = 9.0;

/// Força da senha, devolvida pela função de `.strength(..)`. Desenha 0 a 4 segmentos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Strength {
    /// Nada digitado: barra vazia.
    #[default]
    Empty,
    Weak,
    Fair,
    Good,
    Strong,
}

impl Strength {
    /// Segmentos acesos (0..=4).
    pub fn level(self) -> usize {
        self as usize
    }

    /// Estimativa simples (tamanho + variedade de classes de caractere). Serve de
    /// padrão; apps com política própria passam a sua função em `.strength(..)`.
    pub fn estimate(text: &str) -> Strength {
        if text.is_empty() {
            return Strength::Empty;
        }
        let n = text.chars().count();
        let classes = [
            text.chars().any(|c| c.is_lowercase()),
            text.chars().any(|c| c.is_uppercase()),
            text.chars().any(|c| c.is_ascii_digit()),
            text.chars().any(|c| !c.is_alphanumeric()),
        ]
        .iter()
        .filter(|&&b| b)
        .count();
        let score = match n {
            0..=5 => 0,
            6..=9 => 1,
            10..=13 => 2,
            _ => 3,
        } + classes.saturating_sub(1);
        match score {
            0..=1 => Strength::Weak,
            2..=3 => Strength::Fair,
            4 => Strength::Good,
            _ => Strength::Strong,
        }
    }
}

/// Deslocamento x da tremida `elapsed` depois do início: seno amortecido (spring
/// subamortecido saindo do repouso com velocidade). 0 fora da janela.
pub fn shake_offset(elapsed: Duration) -> f32 {
    if elapsed >= SHAKE_DURATION {
        return 0.0;
    }
    let t = elapsed.as_secs_f32();
    SHAKE_AMPLITUDE * (-SHAKE_DECAY * t).exp() * (SHAKE_OMEGA * t).sin()
}

/// Estado do campo de senha guardado na view.
///
/// ```ignore
/// struct Login { senha: PasswordState }
/// PasswordInput::new("senha", &self.senha, |v: &mut Login| &mut v.senha).render(cx)
/// ```
#[derive(Debug, Clone)]
pub struct PasswordState {
    /// Buffer em modo secreto (capacidade fixa, zerado ao crescer/limpar/soltar).
    pub input: TextInputState,
    /// Senha visível. `Cell`: o render volta a mascarar ao perder o foco.
    pub(crate) revealed: Cell<bool>,
    /// Caps Lock visto pelo campo (`None` = consultar o SO no próximo foco).
    pub(crate) caps: Cell<Option<bool>>,
    /// Tooltip do ícone de Caps Lock.
    pub caps_tip: TooltipState,
    /// Início da última tremida.
    pub(crate) shake_at: Option<Instant>,
}

impl Default for PasswordState {
    fn default() -> Self {
        Self::new()
    }
}

impl PasswordState {
    pub fn new() -> Self {
        Self { input: TextInputState::secret(), revealed: Cell::new(false), caps: Cell::new(None), caps_tip: TooltipState::default(), shake_at: None }
    }

    /// A senha digitada.
    pub fn text(&self) -> &str {
        self.input.text()
    }

    pub fn is_empty(&self) -> bool {
        self.input.is_empty()
    }

    /// Apaga a senha zerando o buffer.
    pub fn clear(&mut self) {
        self.input.clear();
    }

    pub fn is_revealed(&self) -> bool {
        self.revealed.get()
    }

    pub fn set_revealed(&mut self, on: bool) {
        self.revealed.set(on);
    }

    /// Alterna mostrar/ocultar (botão do olho).
    pub fn toggle_revealed(&mut self) {
        self.revealed.set(!self.revealed.get());
    }

    /// Caps Lock conhecido (último evento de tecla ou consulta inicial).
    pub fn caps_lock(&self) -> bool {
        self.caps.get().unwrap_or(false)
    }

    /// Registra o Caps Lock de um evento; `true` se mudou.
    pub(crate) fn note_caps(&self, on: bool) -> bool {
        self.caps.replace(Some(on)) != Some(on)
    }

    /// Treme o campo (senha errada). Com `reduce_motion` não anda.
    pub fn shake(&mut self, cx: &mut EventCx) {
        self.shake_at = Some(Instant::now());
        cx.notify();
    }

    /// Deslocamento da tremida agora e se ainda está tremendo.
    pub(crate) fn shake_now(&self, now: Instant) -> (f32, bool) {
        match self.shake_at {
            Some(at) => {
                let e = now.saturating_duration_since(at);
                (shake_offset(e), e < SHAKE_DURATION)
            }
            None => (0.0, false),
        }
    }
}
