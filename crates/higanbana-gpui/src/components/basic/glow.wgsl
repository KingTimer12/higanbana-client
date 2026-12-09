// glow.wgsl — brilho do botão de execução: faixa de luz diagonal que cruza o botão e descansa
// um pouco antes da próxima passada.
//
// Parâmetros:
//   param(0) = cor de base (rgba, alfa reto): o fundo da variante (pode ser transparente)
//   param(1) = cor do brilho (rgba): o alfa é a intensidade máxima
//   param(2) = (período em s, largura da faixa 0..1, inclinação, fração do período em movimento)
// O `time` vem do Shader (`animated(true)`); com `reduce_motion` o componente nem usa este shader.

fn shade(p: ShadeInput) -> vec4<f32> {
    let base = param(0u);
    let glow = param(1u);
    let cfg = param(2u);
    let period = max(cfg.x, 0.1);
    let width = max(cfg.y, 0.01);
    let moving = clamp(cfg.w, 0.05, 1.0);
    // Fase 0..1 do ciclo; a faixa só anda durante a fração `moving`, depois descansa fora do botão.
    let phase = min(fract(p.time / period) / moving, 1.0);
    let pos = p.uv.x + p.uv.y * cfg.z;
    let head = -width + phase * (1.0 + cfg.z + 2.0 * width);
    let k = smoothstep(1.0, 0.0, abs(pos - head) / width);
    let a = glow.a * k;
    return vec4<f32>(mix(base.rgb, glow.rgb, a), max(base.a, a));
}
