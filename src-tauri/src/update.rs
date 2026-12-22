use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::menu::MenuItem;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogBuilder, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_store::StoreExt;
use tauri_plugin_updater::UpdaterExt;

use crate::jobs;

pub const MENU_ID: &str = "check-for-updates";
const IDLE_LABEL: &str = "Check for Updates…";
// The plugin has no timeout by default, so a stalled connection leaves the menu disabled for good.
// reqwest's timeout covers the whole request until the body is read, so the download one is long
// enough to finish on a slow line
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// The menu item doubles as the progress display: nothing else is on screen during the download,
/// and keeping it disabled stops a second run from starting
struct UpdateMenu<R: Runtime> {
    item: MenuItem<R>,
    busy: AtomicBool,
}

impl<R: Runtime> UpdateMenu<R> {
    fn show(&self, text: &str, enabled: bool) {
        let _ = self.item.set_text(text);
        let _ = self.item.set_enabled(enabled);
    }
}

/// Lets archive jobs start again when the update stops before the restart
struct UpdateInProgress;

impl Drop for UpdateInProgress {
    fn drop(&mut self) {
        jobs::end_update();
    }
}

/// Without a parent, macOS shows a CFUserNotification system alert at a place unrelated to the
/// app's window (sometimes on another display). A sheet makes clear which window it is about
fn message<R: Runtime>(app: &AppHandle<R>, text: String) -> MessageDialogBuilder<R> {
    let builder = app.dialog().message(text);
    match app.get_webview_window("main") {
        Some(window) => builder.parent(&window),
        None => builder,
    }
}

pub fn menu_item<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<MenuItem<R>> {
    let item = MenuItem::with_id(app, MENU_ID, IDLE_LABEL, true, None::<&str>)?;
    app.manage(UpdateMenu {
        item: item.clone(),
        busy: AtomicBool::new(false),
    });
    Ok(item)
}

pub fn check<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<UpdateMenu<R>>() else {
        return;
    };
    // Clicks queued before the item was disabled must not start a second run
    if state.busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let outcome = run(&app).await;
        let state = app.state::<UpdateMenu<R>>();
        state.show(IDLE_LABEL, true);
        state.busy.store(false, Ordering::Release);
        if let Err(message) = outcome {
            let name = app.package_info().name.clone();
            self::message(&app, message)
                .title(format!("Could not update {name}"))
                .kind(MessageDialogKind::Error)
                .show(|_| {});
        }
    });
}

async fn run<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let state = app.state::<UpdateMenu<R>>();
    let name = app.package_info().name.clone();
    state.show("Checking for Updates…", false);

    // The default hook clears every resource (the settings store among them) and hides the windows
    // before the Windows installer is started; if Windows then refuses to start it, the app is left
    // running hidden and broken. On success the process exits at once, skipping the store's own
    // save on exit, so a change still waiting for its autosave is written here
    let store_app = app.clone();
    let update = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        .on_before_exit(move || {
            if let Some(store) = store_app.get_store(crate::SETTINGS_STORE) {
                let _ = store.save();
            }
        })
        .build()
        .map_err(|e| format!("Could not check for updates: {e}"))?
        .check()
        .await
        .map_err(|e| format!("Could not check for updates: {e}"))?;
    let Some(mut update) = update else {
        let current = app.package_info().version.to_string();
        message(app, format!("{name} {current} is the newest version."))
            .title("You're up to date")
            .kind(MessageDialogKind::Info)
            .show(|_| {});
        return Ok(());
    };

    // The plugin installs over the directory three levels above the executable when it is in
    // Contents/MacOS, else over the executable's own directory: run from target/debug (`pnpm tauri
    // dev`), that directory would be replaced
    #[cfg(target_os = "macos")]
    if !runs_from_app_bundle() {
        message(
            app,
            format!("{name} {} is available. This copy is not an installed app, so it cannot update itself.", update.version),
        )
        .title(format!("A new version of {name} is available"))
        .kind(MessageDialogKind::Info)
        .show(|_| {});
        return Ok(());
    }

    let question = format!(
        "{name} {} is available. You have {}.\n\nDownload it, install it and restart {name} now?",
        update.version, update.current_version
    );
    let dialog = message(app, question)
        .title(format!("A new version of {name} is available"))
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Install and Restart".into(),
            "Later".into(),
        ));
    let install = tauri::async_runtime::spawn_blocking(move || dialog.blocking_show())
        .await
        .unwrap_or(false);
    if !install {
        return Ok(());
    }

    // The restart (or, on Windows, the installer closing the app) would cut an archive off half
    // written, so refuse while one runs and keep new ones from starting until the end
    if !jobs::begin_update() {
        message(
            app,
            format!(
                "{name} is still creating or extracting an archive. Choose Check for Updates… again when it has finished."
            ),
        )
        .title("The update was not installed")
        .kind(MessageDialogKind::Info)
        .show(|_| {});
        return Ok(());
    }
    let _in_progress = UpdateInProgress;

    update.timeout = Some(DOWNLOAD_TIMEOUT);
    state.show("Downloading Update…", false);
    let mut received: u64 = 0;
    let mut shown_percent = None;
    // On Windows this does not return: the plugin starts the NSIS installer (which relaunches
    // the app when it is done) and exits the process
    update
        .download_and_install(
            |chunk, total| {
                received += chunk as u64;
                let Some(total) = total.filter(|t| *t > 0) else {
                    return;
                };
                let percent = (received * 100 / total).min(100);
                if shown_percent != Some(percent) {
                    shown_percent = Some(percent);
                    state.show(&format!("Downloading Update… {percent}%"), false);
                }
            },
            || state.show("Installing Update…", false),
        )
        .await
        .map_err(|e| format!("Could not install {name} {}: {e}", update.version))?;

    // restart() relaunches with the launch arguments. The app opens nothing it is given at launch
    // (files come in through drag and drop or the pickers), so they carry no job to redo
    app.restart();
}

#[cfg(target_os = "macos")]
fn runs_from_app_bundle() -> bool {
    std::env::current_exe().is_ok_and(|exe| is_in_app_bundle(&exe))
}

/// `<name>.app/Contents/MacOS/<executable>`
#[cfg(any(target_os = "macos", test))]
fn is_in_app_bundle(exe: &std::path::Path) -> bool {
    let Some(macos) = exe.parent() else {
        return false;
    };
    let Some(contents) = macos.parent() else {
        return false;
    };
    let Some(bundle) = contents.parent() else {
        return false;
    };
    macos.file_name().is_some_and(|n| n == "MacOS")
        && contents.file_name().is_some_and(|n| n == "Contents")
        && bundle.extension().is_some_and(|e| e == "app")
}

#[cfg(test)]
mod tests {
    use super::is_in_app_bundle;
    use std::path::Path;

    #[test]
    fn only_an_executable_inside_an_app_bundle_may_update_itself() {
        assert!(is_in_app_bundle(Path::new("/Applications/Arcvault.app/Contents/MacOS/arcvault")));
        assert!(!is_in_app_bundle(Path::new("/repo/src-tauri/target/debug/arcvault")));
        assert!(!is_in_app_bundle(Path::new("/tmp/Contents/MacOS/arcvault")));
        assert!(!is_in_app_bundle(Path::new("/x/Arcvault.app/Contents/Resources/arcvault")));
        assert!(!is_in_app_bundle(Path::new("arcvault")));
    }
}
