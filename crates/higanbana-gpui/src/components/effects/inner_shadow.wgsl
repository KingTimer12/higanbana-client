// inner_shadow.wgsl — sombra que entra a partir da borda.
//   param(0) = cor (rgba); param(1) = (desfoque, deslocamento x, deslocamento y) em px lógicos

fn shade(p: ShadeInput) -> vec4<f32> {
    let color = param(0u);
    let blur = param(1u).x * p.scale;
    let d = rounded_sdf(p.px - param(1u).yz * p.scale, p.size, p.radius);
    let k = smoothstep(-blur, 0.0, d);
    return vec4<f32>(color.rgb, color.a * k * k);
}
