//! The About window: the version and, on the line below it, the build time in the local time
//! zone of the machine showing it.

use serde::Serialize;
use tauri::{AppHandle, Runtime, WebviewUrl, WebviewWindowBuilder};

/// Menu item id / window label of the About window.
pub const ABOUT_ID: &str = "about";

/// When this binary was built, in seconds since 1970 (UTC). Written by `build.rs`.
const BUILT_AT: &str = env!("ARCVAULT_BUILT_AT");

/// [`BUILT_AT`] as a number. The page converts it to this machine's local time.
fn built_at() -> i64 {
    BUILT_AT.parse().unwrap_or_default()
}

/// The abbreviation the system's time zone data has for the local time zone at `epoch` (`JST`,
/// `PDT`; `+04` where the zone has no letters).
///
/// Asked of the C library rather than of the WebView: `Intl` only knows the abbreviations its
/// display language uses, so an English-language Mac in Tokyo gets `GMT+9` from it.
#[cfg(unix)]
fn zone_abbreviation(epoch: i64) -> Option<String> {
    let time = epoch as libc::time_t;
    // SAFETY: `tm` is plain data for which all zeroes is a valid value, and `localtime_r` only
    // writes to it.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are valid for the call.
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() || tm.tm_zone.is_null() {
        return None;
    }
    // SAFETY: `localtime_r` set `tm_zone` to a NUL-terminated name in the C library's time zone
    // data. That data is a static, fixed-size buffer that is never freed and always ends in NUL;
    // if another thread made the C library reload the zone at this very moment, the bytes could
    // change under us (a wrong name, or one `to_str` rejects), but the read stays inside the
    // buffer. The name is copied straight away.
    let name = unsafe { std::ffi::CStr::from_ptr(tm.tm_zone) }
        .to_str()
        .ok()?
        .trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Windows has no abbreviations for its time zones; the page asks the WebView (`Intl`) instead.
#[cfg(not(unix))]
fn zone_abbreviation(_epoch: i64) -> Option<String> {
    None
}

#[derive(Debug, Serialize)]
pub struct AboutInfo {
    name: String,
    version: String,
    /// Build time in seconds since 1970 (UTC). The page shows it in local time.
    built_at: i64,
    /// The local time zone's abbreviation at `built_at` (`JST`). `None` where the OS has none
    /// (Windows).
    zone: Option<String>,
}

/// What the About window shows. The version comes from tauri.conf.json.
#[tauri::command]
pub fn about_info<R: Runtime>(app: AppHandle<R>) -> AboutInfo {
    let info = app.package_info();
    let built_at = built_at();
    AboutInfo {
        name: info.name.clone(),
        version: info.version.to_string(),
        built_at,
        zone: zone_abbreviation(built_at),
    }
}

/// Open the About window, or bring it to the front if it is already open. The window is
/// destroyed when closed, so each open creates it again.
pub fn show_about_window<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    use tauri::Manager;

    if let Some(win) = app.get_webview_window(ABOUT_ID) {
        win.show()?;
        return win.set_focus();
    }
    WebviewWindowBuilder::new(app, ABOUT_ID, WebviewUrl::App("about".into()))
        .title(format!("About {}", app.package_info().name))
        .inner_size(320.0, 200.0)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .center()
        .build()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_build_script_embeds_the_build_time_as_a_number() {
        assert!(BUILT_AT.parse::<i64>().is_ok(), "{BUILT_AT}");
    }

    #[cfg(unix)]
    #[test]
    fn the_time_zone_has_a_short_name_without_spaces() {
        let zone =
            zone_abbreviation(1_800_000_000).expect("the C library names the local time zone");
        // Which one depends on the machine, but a long name ("Japan Standard Time") would not
        // be one.
        assert!(
            !zone.is_empty() && !zone.contains(char::is_whitespace),
            "{zone}"
        );
    }
}
