//! WGSL -> MSL (Metal) com slots fixos nos dois estágios: buffer(0) uniforms,
//! texture(0) backdrop, sampler(0) sampler. Entradas `vs_main`/`ps_main` num só fonte.
use super::error::ShaderError;
use naga::back::msl;
use naga::valid::ModuleInfo;
use naga::{Module, ResourceBinding};

/// Entradas que o backend Metal procura na biblioteca compilada.
const ENTRIES: [&str; 2] = ["vs_main", "ps_main"];

fn resources() -> msl::EntryPointResources {
    let mut res = msl::EntryPointResources::default();
    let at = |binding| ResourceBinding { group: 0, binding };
    res.resources.insert(at(0), msl::BindTarget { buffer: Some(0), ..Default::default() });
    res.resources.insert(at(1), msl::BindTarget { texture: Some(0), ..Default::default() });
    res.resources.insert(at(2), msl::BindTarget { sampler: Some(msl::BindSamplerTarget::Resource(0)), ..Default::default() });
    res
}

pub(crate) fn write(module: &Module, info: &ModuleInfo) -> Result<String, ShaderError> {
    let mut options = msl::Options { lang_version: (2, 1), fake_missing_bindings: false, ..Default::default() };
    for entry in ENTRIES {
        options.per_entry_point_map.insert(entry.into(), resources());
    }
    let pipeline = msl::PipelineOptions::default();
    let (src, tr) = msl::write_string(module, info, &options, &pipeline)
        .map_err(|e| ShaderError::Native(format!("naga (MSL): {e}")))?;
    // O naga pode renomear entradas que colidem com palavras do MSL; o backend procura os nomes fixos.
    for (ep, name) in module.entry_points.iter().zip(&tr.entry_point_names) {
        let name = name.as_ref().map_err(|e| ShaderError::Native(format!("naga (MSL {}): {e}", ep.name)))?;
        if ENTRIES.contains(&ep.name.as_str()) && name != &ep.name {
            return Err(ShaderError::Native(format!("naga (MSL): entrada {} virou {name}", ep.name)));
        }
    }
    Ok(src)
}
