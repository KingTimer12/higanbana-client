//! RunTimer: cronômetro de "execução viva" (`mm:ss.d`) para tarefas em andamento.
//!
//! O tempo mora no `RunTimerState` (na view): `start`/`stop`/`reset` recebem o instante, então a
//! lógica é pura e testável sem árvore. Enquanto corre, o componente se reagenda com
//! `request_redraw_in(100 ms)` (10 quadros/s, o passo do décimo); parado, não agenda nada.
use super::Component;
use crate::cx::RenderCx;
use crate::element::{div, text, Element, CODE_FONT};
use crate::style::Styled;
use std::time::{Duration, Instant};

/// Intervalo entre repinturas: um décimo de segundo (10 fps).
pub const RUN_TIMER_TICK: Duration = Duration::from_millis(100);

/// Formata `d` como `mm:ss.d` (décimo truncado, minutos sem limite); a partir de 1 h vira
/// `h:mm:ss.d`.
pub fn format_elapsed(d: Duration) -> String {
    let tenths = d.as_millis() / 100;
    let (secs, t) = (tenths / 10, tenths % 10);
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}.{t}")
    } else {
        format!("{:02}:{s:02}.{t}", secs / 60)
    }
}

/// Relógio de uma execução: parado, correndo ou pausado com o tempo acumulado.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunTimerState {
    /// Tempo já acumulado em trechos anteriores.
    acc: Duration,
    /// Início do trecho em curso; `None` = parado.
    since: Option<Instant>,
}

impl RunTimerState {
    /// Zera e começa a contar em `now`.
    pub fn start(&mut self, now: Instant) {
        self.acc = Duration::ZERO;
        self.since = Some(now);
    }

    /// Retoma de onde parou (nada se já corre).
    pub fn resume(&mut self, now: Instant) {
        self.since.get_or_insert(now);
    }

    /// Para guardando o tempo decorrido.
    pub fn stop(&mut self, now: Instant) {
        self.acc = self.elapsed(now);
        self.since = None;
    }

    /// Para e zera.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn is_running(&self) -> bool {
        self.since.is_some()
    }

    /// Tempo decorrido em `now`.
    pub fn elapsed(&self, now: Instant) -> Duration {
        self.acc + self.since.map_or(Duration::ZERO, |s| now.saturating_duration_since(s))
    }
}

/// `RunTimer::new(&self.cron)`: texto monoespaçado `mm:ss.d`, na cor de texto do tema.
pub struct RunTimer<'a> {
    state: &'a RunTimerState,
    size: Option<f32>,
    format: fn(Duration) -> String,
    tick: Duration,
}

impl<'a> RunTimer<'a> {
    pub fn new(state: &'a RunTimerState) -> Self {
        Self { state, size: None, format: format_elapsed, tick: RUN_TIMER_TICK }
    }

    /// Como escrever o tempo (padrão: `format_elapsed`, `mm:ss.d`). Função pura: vale também para
    /// mostrar a mesma duração fora do cronômetro. Com precisão de segundos, combine com `.tick`.
    pub fn format(mut self, f: fn(Duration) -> String) -> Self {
        self.format = f;
        self
    }

    /// Intervalo entre repinturas enquanto corre (padrão: `RUN_TIMER_TICK`, 100 ms).
    pub fn tick(mut self, every: Duration) -> Self {
        self.tick = every.max(Duration::from_millis(16));
        self
    }

    /// Tamanho do texto em px (padrão: `typography.sm`).
    pub fn size(mut self, px: f32) -> Self {
        self.size = Some(px);
        self
    }
}

impl<V: 'static> Component<V> for RunTimer<'_> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let now = cx.now();
        // Só corre quando há trecho em curso: em repouso nenhum redraw fica agendado.
        if self.state.is_running() {
            cx.request_redraw_in(self.tick);
        }
        let t = cx.theme();
        let (fg, muted, size) = (t.foreground, t.muted_foreground, self.size.unwrap_or(t.typography.sm));
        let color = if self.state.is_running() { fg } else { muted };
        div().child(text((self.format)(self.state.elapsed(now))).font_family(CODE_FONT).text_size(size).text_color(color))
    }
}
