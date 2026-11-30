//! Windows-only resource build: embed the app icon and VERSIONINFO into
//! `silkbom.exe` (GUI) without adding a resource-crate dependency.
//!
//! Also declares the compile-time inputs read by macros (`locales/*.yml` via
//! `rust_i18n!`) and `include_bytes!` (assets). Without these declarations a
//! text-only translation edit does not recompile this crate and historically
//! required touching a source file.

use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for dir in ["locales", "assets"] {
        let Ok(entries) = std::fs::read_dir(manifest_dir.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    windows_main();
}

#[cfg(windows)]
fn windows_main() {
    use std::env;
    use std::fs;
    use std::process::Command;

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let icon = manifest_dir.join("../../assets/ibom/ibom.ico");
    assert!(
        icon.is_file(),
        "embedded GUI icon exists: {}",
        icon.display()
    );
    println!("cargo:rerun-if-changed={}", icon.display());

    // GUI crate inherits the workspace version, so VERSIONINFO matches the CLI.
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_owned());
    let mut parts = version
        .split('.')
        .map(|part| part.parse::<u16>().unwrap_or(0));
    let version_tuple = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    );
    let rc_source = format!(
        r#"1 ICON "{icon}"

1 VERSIONINFO
 FILEVERSION {v0},{v1},{v2},{v3}
 PRODUCTVERSION {v0},{v1},{v2},{v3}
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x0L
 FILEOS 0x00040000L
 FILETYPE 0x00000001L
 FILESUBTYPE 0x00000000L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Silkbom"
      VALUE "FileDescription", "Silkbom GUI"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "silkbom"
      VALUE "LegalCopyright", "Copyright (C) 2026 Silkbom contributors. GPL-3.0-only."
      VALUE "OriginalFilename", "silkbom.exe"
      VALUE "ProductName", "Silkbom"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 0x04B0
  END
END
"#,
        icon = rc_escape(&icon.to_string_lossy()),
        v0 = version_tuple.0,
        v1 = version_tuple.1,
        v2 = version_tuple.2,
        v3 = version_tuple.3,
        version = rc_escape(&version),
    );

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let rc_path = out_dir.join("silkbom_gui.rc");
    let res_path = out_dir.join("silkbom_gui.res");
    fs::write(&rc_path, rc_source).expect("write generated .rc");

    let rc_exe = find_rc_exe().expect(
        "Windows SDK rc.exe not found; install Windows 10 SDK or set RC to rc.exe explicitly",
    );
    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status()
        .unwrap_or_else(|e| panic!("failed to run {}: {e}", rc_exe.display()));
    assert!(status.success(), "rc.exe failed with {status}");

    println!("cargo:rustc-link-arg={}", res_path.display());
}

#[cfg(windows)]
fn rc_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(windows)]
fn find_rc_exe() -> Option<PathBuf> {
    use std::env;

    let host_arch = match env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "x86",
        _ => "x64",
    };

    if let Some(rc) = env::var_os("RC").map(PathBuf::from) {
        if rc.is_file() {
            return Some(rc);
        }
    }

    if let Some(bin) = env::var_os("WindowsSdkVerBinPath").map(PathBuf::from) {
        let candidate = bin.join(host_arch).join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
        let candidate = bin.join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(sdk) = env::var_os("WindowsSdkDir").map(PathBuf::from) {
        roots.push(sdk);
    }
    for key in ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432"] {
        if let Some(pf) = env::var_os(key).map(PathBuf::from) {
            roots.push(pf.join("Windows Kits").join("10"));
            roots.push(pf.join("Windows Kits").join("8.1"));
        }
    }

    for root in roots {
        if let Some(found) = find_rc_under(&root, host_arch) {
            return Some(found);
        }
    }
    None
}

#[cfg(windows)]
fn find_rc_under(root: &Path, host_arch: &str) -> Option<PathBuf> {
    use std::fs;

    let bin = root.join("bin");
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(&bin) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.file_name().and_then(|n| n.to_str()).is_some() {
                dirs.push(path);
            }
        }
    }
    // Versioned SDK dirs (10.0.26100.0) should win over the unversioned
    // compatibility shim, and newer versions should win over older ones.
    dirs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    dirs.push(bin.clone());

    for dir in dirs {
        for candidate in [dir.join(host_arch).join("rc.exe"), dir.join("rc.exe")] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
