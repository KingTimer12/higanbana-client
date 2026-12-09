// welcome_gradient.wgsl — fundo suave da tela de boas-vindas: duas manchas de cor que vagueiam
// devagar sobre o `background` do tema.
//
// Parâmetros:
//   param(0) = cor de fundo (rgba): o `background` do tema
//   param(1) = cor da primeira mancha (rgba): o alfa é a intensidade máxima
//   param(2) = cor da segunda mancha (rgba): idem
//   param(3) = (velocidade, 0, 0, 0)
// O `time` vem do Shader (`animated(true)`); com `reduce_motion` o componente nem usa este shader.

fn blob(uv: vec2<f32>, c: vec2<f32>, r: f32) -> f32 {
    let d = uv - c;
    return exp(-dot(d, d) / (r * r));
}

fn shade(p: ShadeInput) -> vec4<f32> {
    let bg = param(0u);
    let c1 = param(1u);
    let c2 = param(2u);
    let t = p.time * param(3u).x;
    let aspect = p.size.x / max(p.size.y, 1.0);
    let uv = vec2<f32>(p.uv.x * aspect, p.uv.y);
    let k1 = blob(uv, vec2<f32>(aspect * (0.30 + 0.14 * sin(t * 1.1)), 0.30 + 0.16 * cos(t * 0.9)), 0.55) * c1.a;
    let k2 = blob(uv, vec2<f32>(aspect * (0.72 + 0.12 * cos(t * 0.8 + 1.0)), 0.75 + 0.14 * sin(t * 1.3)), 0.50) * c2.a;
    var rgb = mix(bg.rgb, c1.rgb, k1);
    rgb = mix(rgb, c2.rgb, k2);
    return vec4<f32>(rgb, bg.a);
}
