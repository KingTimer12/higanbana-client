// sparkline.wgsl — polilinha antisserrilhada com até 64 pontos igualmente espaçados em x.
//
// Parâmetros:
//   param(0)     = cor da linha (rgba, alfa reto)
//   param(1)     = (n pontos, espessura em px lógicos, margem vertical em px lógicos, 0)
//   param(2..9)  = alturas 0..1 (0 = base), duas por f32: alto * 4096 + baixo, 12 bits cada
//                  (inteiros até 2^24 são exatos em f32). Ponto i em param(2 + i/8), componente (i%8)/2.

fn spark_value(i: u32) -> f32 {
    let v = param(2u + i / 8u);
    let j = (i % 8u) / 2u;
    var f = v.x;
    if (j == 1u) {
        f = v.y;
    } else if (j == 2u) {
        f = v.z;
    } else if (j == 3u) {
        f = v.w;
    }
    let hi = floor(f / 4096.0);
    let lo = f - hi * 4096.0;
    return select(lo, hi, i % 2u == 0u) / 4095.0;
}

fn spark_point(i: u32, n: u32, size: vec2<f32>, pad: f32) -> vec2<f32> {
    let x = f32(i) / f32(n - 1u) * size.x;
    let y = pad + (1.0 - spark_value(i)) * (size.y - 2.0 * pad);
    return vec2<f32>(x, y);
}

// Distância do ponto ao segmento ab.
fn spark_seg(q: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let qa = q - a;
    let ba = b - a;
    let h = clamp(dot(qa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(qa - ba * h);
}

fn shade(p: ShadeInput) -> vec4<f32> {
    let color = param(0u);
    let cfg = param(1u);
    let n = u32(cfg.x);
    if (n < 2u) {
        return vec4<f32>(0.0);
    }
    let w = cfg.y * p.scale;
    let pad = cfg.z * p.scale;
    let step = p.size.x / f32(n - 1u);
    // Só os segmentos perto da coluna do pixel; ±2 cobre linhas mais grossas que o passo.
    let k = i32(floor(p.px.x / max(step, 1e-3)));
    var d = 1e9;
    for (var o = -2; o <= 2; o += 1) {
        let s = k + o;
        if (s >= 0 && s < i32(n) - 1) {
            let a = spark_point(u32(s), n, p.size, pad);
            let b = spark_point(u32(s + 1), n, p.size, pad);
            d = min(d, spark_seg(p.px, a, b));
        }
    }
    let alpha = clamp(w * 0.5 + 0.5 - d, 0.0, 1.0);
    return vec4<f32>(color.rgb, color.a * alpha);
}
