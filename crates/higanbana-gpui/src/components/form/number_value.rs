//! Lógica pura do `NumberInput`: ler o texto, limitar à faixa, dar passos e formatar.

/// Faixa, passo e casas decimais de um `NumberInput`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberRange {
    pub min: f64,
    pub max: f64,
    /// Passo das setas, da roda e dos botões (Shift = ×10).
    pub step: f64,
    /// Casas decimais mostradas (o valor é arredondado a elas).
    pub decimals: usize,
}

impl Default for NumberRange {
    fn default() -> Self {
        Self { min: f64::MIN, max: f64::MAX, step: 1.0, decimals: 0 }
    }
}

impl NumberRange {
    /// Limita a `[min, max]` e arredonda às casas decimais.
    pub fn clamp(&self, v: f64) -> f64 {
        let p = 10f64.powi(self.decimals.min(12) as i32);
        let v = (v * p).round() / p;
        if self.max < self.min { self.min } else { v.clamp(self.min, self.max) }
    }

    /// `v` andando `n` passos (negativo = para baixo), já limitado.
    pub fn step_by(&self, v: f64, n: i32) -> f64 {
        self.clamp(v + self.step * n as f64)
    }

    /// Texto do valor com as casas decimais da faixa (sem `-0`).
    pub fn format(&self, v: f64) -> String {
        let s = format!("{:.*}", self.decimals, v);
        if s.starts_with('-') && s[1..].chars().all(|c| c == '0' || c == '.') { s[1..].to_owned() } else { s }
    }

    /// Lê o texto digitado e limita à faixa; `None` se não for número.
    pub fn parse(&self, text: &str) -> Option<f64> {
        parse_number(text).map(|v| self.clamp(v))
    }
}

/// Lê um número: espaços nas pontas são ignorados, vírgula vale como ponto decimal
/// e `+`/`-` na frente são aceitos. Vazio, `NaN` e infinitos dão `None`.
pub fn parse_number(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+')) {
        return None;
    }
    let v: f64 = t.replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v)
}
