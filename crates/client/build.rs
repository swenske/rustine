//! Windows builds carry the icon and the version details that Explorer and
//! the task bar show. Nothing to do for other targets.

use std::env;
use std::fs;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon/rustine.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = env::var("CARGO_PKG_VERSION").expect("cargo sets the version");
    let mut numbers = version
        .split(['.', '-', '+'])
        .map(|part| part.parse::<u16>().unwrap_or(0));
    let (major, minor, patch) = (
        numbers.next().unwrap_or(0),
        numbers.next().unwrap_or(0),
        numbers.next().unwrap_or(0),
    );
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("cargo sets the manifest directory");
    // Resource scripts take forward slashes on every host.
    let icon = Path::new(&manifest_dir)
        .join("assets/icon/rustine.ico")
        .display()
        .to_string()
        .replace('\\', "/");
    // 0x40C: French; 1200: Unicode.
    let script = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040C04B0"
    BEGIN
      VALUE "CompanyName", "Rustine"
      VALUE "FileDescription", "Rustine"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "rustine"
      VALUE "LegalCopyright", "GPL-3.0-or-later"
      VALUE "OriginalFilename", "rustine.exe"
      VALUE "ProductName", "Rustine"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x40C, 1200
  END
END
"#
    );
    let out_dir = env::var("OUT_DIR").expect("cargo sets the output directory");
    let path = Path::new(&out_dir).join("rustine.rc");
    fs::write(&path, script).expect("cannot write the resource script");
    embed_resource::compile(&path, embed_resource::NONE)
        .manifest_optional()
        .expect("cannot compile the Windows resources");
}
