// beam.wgsl — facho de luz correndo pela borda.
//   param(0) = cor da ponta; param(1) = cor da cauda
//   param(2) = (espessura, brilho para dentro) em px lógicos, comprimento 0..1, período em s
//              (período 0 = contorno inteiro, parado)

fn shade(p: ShadeInput) -> vec4<f32> {
    let cfg = param(2u);
    let width = max(cfg.x * p.scale, 1.0);
    let glow = cfg.y * p.scale;
    let d = rounded_sdf(p.px, p.size, p.radius);
    // Longe da borda não há nada a calcular (a maior parte do card).
    if (d < -(width + glow * 3.0)) {
        return vec4<f32>(0.0);
    }
    let line = smoothstep(-width - 0.5, -width + 0.5, d);
    let halo = select(0.0, exp(min(d + width, 0.0) / max(glow, 0.001)) * 0.35, glow > 0.0);
    var along = 1.0;
    if (cfg.w > 0.0) {
        // Volta 0..1 pelo ângulo, com a caixa normalizada para a velocidade não disparar nos cantos.
        let q = (p.px / p.size - 0.5) * 2.0;
        let turn = atan2(q.y, q.x) / 6.2831853;
        let phase = fract(turn - p.time / cfg.w);
        // Cauda longa e ponta curta, sem corte seco.
        along = smoothstep(1.0 - cfg.z, 0.96, phase) * (1.0 - smoothstep(0.96, 1.0, phase));
    }
    let c = mix(param(1u), param(0u), along);
    return vec4<f32>(c.rgb, c.a * along * max(line, halo));
}
