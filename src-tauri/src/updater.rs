use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

/// Installs a newer release if one exists. Windows closes the app during install,
/// so the shell restores the taskbar and screen space first.
#[cfg_attr(debug_assertions, allow(dead_code))]
pub async fn install_if_available(app: AppHandle) -> tauri_plugin_updater::Result<()> {
    let Some(update) = app.updater()?.check().await? else {
        return Ok(());
    };
    let bytes = update.download(|_, _| {}, || {}).await?;
    crate::cleanup(&app);
    update.install(bytes)?;
    app.restart();
}
