// skeleton.wgsl — shimmer do Skeleton: faixa de brilho diagonal varrendo o bloco `muted`.
//
// Parâmetros:
//   param(0) = cor de base (rgba, alfa reto): o `muted` do tema
//   param(1) = cor do brilho (rgba): composta sobre a base, com o alfa dela como intensidade máxima
//   param(2) = (período em s, largura da faixa 0..1, inclinação, 0)
// O `time` vem do Shader (`animated(true)`); com `reduce_motion` o componente nem usa este shader.

fn shade(p: ShadeInput) -> vec4<f32> {
    let base = param(0u);
    let glow = param(1u);
    let cfg = param(2u);
    let period = max(cfg.x, 0.1);
    let width = max(cfg.y, 0.01);
    // Posição do pixel ao longo da diagonal e cabeça da faixa, que entra antes e sai depois.
    let pos = p.uv.x + p.uv.y * cfg.z;
    let head = -width + fract(p.time / period) * (1.0 + cfg.z + 2.0 * width);
    let d = abs(pos - head) / width;
    let k = smoothstep(1.0, 0.0, d);
    let a = glow.a * k;
    // Brilho sobre a base (alfa reto): mistura a cor e mantém a opacidade da base.
    return vec4<f32>(mix(base.rgb, glow.rgb, a), base.a);
}
