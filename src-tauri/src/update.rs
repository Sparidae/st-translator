use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

pub fn enabled(app: &AppHandle) -> bool {
    app.updater().is_ok()
}

async fn latest(app: &AppHandle) -> Result<Option<Update>, String> {
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| match error {
            Error::EmptyEndpoints => "此版本未配置在线更新，请使用新版安装包升级。".to_owned(),
            _ => error.to_string(),
        })?;
    updater
        .check()
        .await
        .map_err(|error| format!("无法检查更新：{error}"))
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    Ok(latest(&app).await?.map(|update| update.version))
}

#[tauri::command]
pub async fn install_update(app: AppHandle, version: String) -> Result<(), String> {
    let mut update = latest(&app)
        .await?
        .filter(|update| update.version == version)
        .ok_or("可用版本已变化，请重新检查更新。")?;
    update.timeout = None;
    let desktop = app.state::<crate::Desktop>();
    {
        let mut mode = desktop.mode.lock().unwrap();
        if *mode != "idle" {
            return Err("请在翻译结束后再安装更新".into());
        }
        *mode = "update";
    }
    let result = update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|error| format!("安装更新失败：{error}"));
    *desktop.mode.lock().unwrap() = "idle";
    result
}
