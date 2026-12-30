// spotlight.wgsl — luz radial em volta de um ponto.
//   param(0) = cor (o alfa é a força no centro); param(1) = (x, y, raio) em px lógicos

fn shade(p: ShadeInput) -> vec4<f32> {
    let spot = param(1u).xyz * p.scale;
    let k = 1.0 - smoothstep(0.0, spot.z, distance(p.px, spot.xy));
    return vec4<f32>(param(0u).rgb, param(0u).a * k);
}
