//! Leitura do backbuffer (testes e captura do quadro): copia para um buffer MAP_READ e
//! bloqueia até o mapeamento. Chamado entre submit e end_frame.

use super::device::{Gpu, READBACK_BYTES};
use super::surface::Window;
use super::{fail, Res};
use crate::*;

/// Pixels BGRA8 do retângulo `at` com B no byte baixo (igual ao D3D11), linhas contíguas.
pub fn region(gpu: &Gpu, win: &Window, at: hg_region, out: &mut [u32]) -> Res<()> {
    let Some(frame) = win.frame.as_ref() else { return fail(HG_ERR_INVALID, c"wgpu: sem frame ativo") };
    let (w, h) = win.size();
    if at.x + at.w > w || at.y + at.h > h { return fail(HG_ERR_INVALID, c"wgpu: leitura fora da superfície") }
    if !frame.texture.usage().contains(wgpu::TextureUsages::COPY_SRC) {
        return fail(HG_ERR_UNAVAILABLE, c"wgpu: superfície sem COPY_SRC");
    }
    let pitch = (at.w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let bytes = u64::from(pitch) * u64::from(at.h);
    // Um pixel (testes) usa o buffer do device; o quadro inteiro, um só dele.
    let own = (bytes > READBACK_BYTES).then(|| {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None, size: bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
        })
    });
    let buffer = own.as_ref().unwrap_or(&gpu.readback);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &frame.texture, mip_level: 0,
            origin: wgpu::Origin3d { x: at.x, y: at.y, z: 0 }, aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: None },
        },
        wgpu::Extent3d { width: at.w, height: at.h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    let slice = buffer.slice(..bytes);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let wait = wgpu::PollType::Wait { submission_index: None, timeout: None };
    if gpu.device.poll(wait).is_err() { return fail(HG_ERR_DEVICE, c"wgpu: poll falhou") }
    match slice.get_mapped_range() {
        Ok(view) => {
            for (row, line) in out.chunks_exact_mut(at.w as usize).enumerate() {
                let src = &view[row * pitch as usize..][..at.w as usize * 4];
                for (px, b) in line.iter_mut().zip(src.chunks_exact(4)) {
                    *px = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                }
            }
        }
        Err(_) => return fail(HG_ERR_DEVICE, c"wgpu: map do readback falhou"),
    };
    buffer.unmap();
    Ok(())
}
