//! The user's part of Windows' registry, written by `reg.exe` (nothing
//! of the system's own interfaces, and no `unsafe`): what the game says
//! of itself there. The start with the computer (`autostart.rs`), and the
//! name and picture its notifications go under (`away.rs`): Windows shows
//! none from a program that has not said them. The uninstaller takes
//! both away (`installer/windows/rustine.nsi`).

use std::path::Path;

/// The name the game's notifications go under (Windows' Application
/// User Model ID).
pub const APP_ID: &str = "Rustine";
/// Where it is said.
const APP_ID_KEY: &str = r"HKCU\Software\Classes\AppUserModelId\Rustine";

/// `reg.exe`, without a console window flashing by.
pub fn reg(args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = crate::instance::program("reg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("reg: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("reg {}: {status}", args.first().unwrap_or(&"")))
    }
}

/// The name, and the picture (`icon`, a PNG), the game's notifications
/// go under.
pub fn name_notifications(icon: Option<&Path>) -> Result<(), String> {
    let add = |value: &str, data: &str| {
        reg(&[
            "add", APP_ID_KEY, "/v", value, "/t", "REG_SZ", "/d", data, "/f",
        ])
    };
    add("DisplayName", "Rustine")?;
    match icon {
        Some(icon) => add("IconUri", &icon.to_string_lossy()),
        None => Ok(()),
    }
}
