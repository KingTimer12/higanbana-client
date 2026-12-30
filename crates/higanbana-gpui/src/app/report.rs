//! O que cada quadro custou e por quê: `cx.last_frame()`, o painel de `show_stats` e o log de
//! `HIGANBANA_FRAMES=1`.
use std::time::{Duration, Instant};

/// Quanto trabalho um quadro teve, do mais barato ao mais caro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum FrameWork {
    /// Nada a fazer.
    #[default]
    Clean,
    /// Só pintura (hover, rolagem, animação resolvida na pintura, sinal).
    Repaint,
    /// Layout de novo com os mesmos elementos.
    Relayout,
    /// `View::render` de novo.
    Rebuild,
}

impl FrameWork {
    pub fn label(self) -> &'static str {
        match self {
            FrameWork::Clean => "parado",
            FrameWork::Repaint => "pintura",
            FrameWork::Relayout => "layout",
            FrameWork::Rebuild => "render",
        }
    }
}

/// Medidas do último quadro (tempos de CPU na thread da UI) e contagens desde a abertura.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameReport {
    pub work: FrameWork,
    /// `View::render`.
    pub view: Duration,
    /// Árvore, layout e movimento.
    pub layout: Duration,
    /// Imagens, ícones e gravação da lista de desenho.
    pub paint: Duration,
    /// Comparação com o quadro anterior, envio à GPU e present (com vsync, inclui a espera).
    pub present: Duration,
    pub nodes: u32,
    /// Nós que `cx.memo` trouxe prontos.
    pub reused: u32,
    /// Parte da janela redesenhada, 0..1 (0 = quadro igual ao da tela, nem apresentado).
    pub drawn: f32,
    pub renders: u64,
    pub layouts: u64,
    pub repaints: u64,
    /// Quadros descartados por saírem iguais ao da tela.
    pub skipped: u64,
}

/// Cronômetro das fases de um quadro.
pub(super) struct Phases {
    last: Instant,
    trace: bool,
    pub report: FrameReport,
}

impl Phases {
    pub fn new() -> Self {
        Phases { last: Instant::now(), trace: std::env::var_os("HIGANBANA_FRAMES").is_some_and(|v| v != "0"), report: FrameReport::default() }
    }

    pub fn begin(&mut self, work: FrameWork) {
        let r = &mut self.report;
        (r.work, r.view, r.layout, r.paint, r.present) = (work, Duration::ZERO, Duration::ZERO, Duration::ZERO, Duration::ZERO);
        self.last = Instant::now();
    }

    /// Tempo desde a última marca.
    pub fn lap(&mut self) -> Duration {
        let now = Instant::now();
        now - std::mem::replace(&mut self.last, now)
    }

    pub fn end(&mut self, drawn: f32) {
        self.report.drawn = drawn;
        self.report.count();
        if self.trace {
            eprintln!("higanbana-gpui: {}", self.report.line());
        }
    }
}

impl FrameReport {
    fn count(&mut self) {
        match self.work {
            FrameWork::Clean => {}
            FrameWork::Repaint => self.repaints += 1,
            FrameWork::Relayout => self.layouts += 1,
            FrameWork::Rebuild => self.renders += 1,
        }
        self.skipped += u64::from(self.drawn <= 0.0);
    }

    /// Uma linha para log e painel.
    pub fn line(&self) -> String {
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        format!(
            "{}: view {:.2} layout {:.2} pintura {:.2} envio {:.2} ms, {} nós ({} prontos), {:.0}% da janela | render {} layout {} pintura {} iguais {}",
            self.work.label(),
            ms(self.view),
            ms(self.layout),
            ms(self.paint),
            ms(self.present),
            self.nodes,
            self.reused,
            self.drawn * 100.0,
            self.renders,
            self.layouts,
            self.repaints,
            self.skipped,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conta_por_tipo_e_os_iguais() {
        let mut p = Phases::new();
        for (w, drawn) in [(FrameWork::Rebuild, 1.0), (FrameWork::Repaint, 0.02), (FrameWork::Repaint, 0.0)] {
            p.begin(w);
            p.end(drawn);
        }
        let r = p.report;
        assert_eq!((r.renders, r.layouts, r.repaints, r.skipped), (1, 0, 2, 1));
        assert!(r.line().starts_with("pintura: "));
    }

    #[test]
    fn fases_somam_o_tempo_passado() {
        let mut p = Phases::new();
        p.begin(FrameWork::Repaint);
        std::thread::sleep(Duration::from_millis(5));
        let a = p.lap();
        let b = p.lap();
        assert!(a >= Duration::from_millis(5) && b < a, "{a:?} {b:?}");
    }
}
