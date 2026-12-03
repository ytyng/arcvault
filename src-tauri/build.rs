use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    emit_build_time();
    tauri_build::build()
}

/// Embeds the time of the build as `ARCVAULT_BUILT_AT` (seconds since 1970, UTC) for the About
/// window. It is a number, not a formatted string, so that the window can show it in the time
/// zone of the machine it runs on: releases are built by GitHub Actions in UTC.
fn emit_build_time() {
    /// 9999-12-30 23:59:59 UTC, so that even UTC+14 stays in 9999. A later time does not fit the
    /// four-digit year the window shows, and far later ones make the page's `Date` / `Intl` throw.
    const LATEST_SHOWABLE: u64 = 253_402_214_399;
    // The convention of reproducible builds: when it is set, it stands for the time of the build.
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    let built_at = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        // A value the window cannot show is ignored, as an unparsable one is: the clock is used.
        .filter(|&value| value <= LATEST_SHOWABLE)
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs())
        });
    println!("cargo:rustc-env=ARCVAULT_BUILT_AT={built_at}");
    // tauri-build only emits rerun-if-changed for its config files, so a build that only changed
    // the sources would keep an old time. Watching a path that never exists runs this script on
    // every release build. Development builds leave it out so that they are not recompiled every
    // time; their time can be old.
    if std::env::var("PROFILE").is_ok_and(|profile| profile == "release") {
        println!("cargo:rerun-if-changed=rerun-on-every-release-build");
    }
}
