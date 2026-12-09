// frost.wgsl — painel fosco: o que está atrás, desfocado, sob uma tinta do tema.
//
// Parâmetros:
//   param(0) = tinta (rgba): cor do painel; o alfa é a força (0 = só o desfoque, 1 = opaco)
//   param(1) = (raio do desfoque em px lógicos, 0, 0, 0)
// Sem animação. O backdrop só cobre o retângulo +- 64 px físicos, e o raio é limitado a isso.

fn shade(p: ShadeInput) -> vec4<f32> {
    let tint = param(0u);
    let radius = param(1u).x * p.scale;
    let behind = backdrop_blur(p.screen, radius).rgb;
    return vec4<f32>(mix(behind, tint.rgb, tint.a), 1.0);
}
