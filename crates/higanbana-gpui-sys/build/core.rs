//! Compila o core C (`crates/higanbana-gpui/core`); cada subpasta de `src` vira include dir.
//!
//! Windows: todos os `.c`, menos `platform/macos` e `backends/metal`.
//! macOS: os `.c` portáveis + `.m` (Objective-C, ARC) de `platform/macos` e `backends/metal`;
//! o que é Win32/DirectWrite/D3D/GL/Vulkan fica de fora.

use std::path::{Path, PathBuf};

const WINDOWS_LIBS: &[&str] = &["user32", "gdi32", "dxguid", "shell32", "imm32", "advapi32", "ole32", "uuid"];
const MACOS_FRAMEWORKS: &[&str] =
    &["Cocoa", "QuartzCore", "Metal", "CoreText", "CoreGraphics", "CoreFoundation", "Carbon"];

/// Só macOS compila estas pastas.
const MACOS_ONLY: &[&str] = &["platform/macos", "backends/metal"];

/// Só Windows compila estas pastas/arquivos (caminho relativo a `src`, com `/`).
const WINDOWS_ONLY: &[&str] = &[
    "backends/d3d11",
    "backends/d3d12",
    "backends/opengl",
    "backends/vulkan",
    "clipboard",
    "detect",
    "video",
    "text/font_files.c",
    "text/shape_cache.c",
    "text/text_hit.c",
    "text/text_layout.c",
    "text/text_renderer.c",
    "text/text_system.c",
    "text/text_utf.c",
    "window/cursor.c",
    "window/decor.c",
    "window/drop_win32.c",
    "window/dpi.c",
    "window/input.c",
    "window/shell_win32.c",
    "window/system_win32.c",
    "window/wait.c",
    "window/window_win32.c",
];

#[derive(Clone, Copy, PartialEq)]
enum Os {
    Windows,
    MacOs,
}

fn excluded(rel: &str, os: Os) -> bool {
    let list = match os {
        Os::Windows => MACOS_ONLY,
        Os::MacOs => WINDOWS_ONLY,
    };
    list.iter().any(|p| rel == *p || rel.starts_with(&format!("{p}/")))
}

fn walk(root: &Path, dir: &Path, os: Os, sources: &mut Vec<PathBuf>, dirs: &mut Vec<PathBuf>) {
    dirs.push(dir.to_path_buf());
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        if excluded(&rel, os) {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, os, sources, dirs);
        } else if path.extension().is_some_and(|e| e == "c" || (os == Os::MacOs && e == "m")) {
            sources.push(path);
        }
    }
}

fn target_os() -> Os {
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("windows") => Os::Windows,
        Ok("macos") => Os::MacOs,
        other => panic!("higanbana-gpui-sys: plataforma não suportada ({other:?}); só Windows e macOS"),
    }
}

pub fn compile(core: &Path, out: &Path) {
    let os = target_os();
    let src = core.join("src");
    let (mut sources, mut dirs) = (Vec::new(), Vec::new());
    walk(&src, &src, os, &mut sources, &mut dirs);
    let mut build = cc::Build::new();
    build.files(&sources).include(core.join("include")).includes(&dirs).include(out).warnings(true);
    match os {
        Os::Windows => {
            build.define("WIN32_LEAN_AND_MEAN", None).define("UNICODE", None).flag_if_supported("/std:c11");
        }
        Os::MacOs => {
            // `.c` em C11; `.m` com ARC (o cc passa as flags a todos, o clang ignora -fobjc-arc no C).
            build.flag("-std=c11").flag("-fobjc-arc").flag("-Wno-unused-parameter");
        }
    }
    build.compile("hgui");
    match os {
        Os::Windows => {
            for lib in WINDOWS_LIBS {
                println!("cargo:rustc-link-lib={lib}");
            }
        }
        Os::MacOs => {
            for fw in MACOS_FRAMEWORKS {
                println!("cargo:rustc-link-lib=framework={fw}");
            }
        }
    }
}
