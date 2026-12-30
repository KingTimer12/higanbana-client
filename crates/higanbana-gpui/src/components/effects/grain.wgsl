// grain.wgsl — ruído fino, um valor por pixel físico, claro ou escuro.
//   param(0).x = força 0..1

fn noise(cell: vec2<f32>) -> f32 {
    var n = u32(cell.x) * 374761393u + u32(cell.y) * 668265263u;
    n = (n ^ (n >> 13u)) * 1274126177u;
    n = n ^ (n >> 16u);
    return f32(n & 65535u) / 65535.0;
}

fn shade(p: ShadeInput) -> vec4<f32> {
    let v = noise(floor(p.px)) * 2.0 - 1.0;
    return vec4<f32>(vec3<f32>(step(0.0, v)), abs(v) * param(0u).x);
}
