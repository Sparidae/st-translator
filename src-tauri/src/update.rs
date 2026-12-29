use rfd::{AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel};
use std::{sync::Mutex, time::Duration};
use tauri::{AppHandle, Emitter, Manager, Wry, menu::MenuItem};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

pub struct Status {
    pub item: Option<MenuItem<Wry>>,
    pub available: Mutex<Option<String>>,
}

fn tray_label(version: Option<&str>) -> String {
    match version {
        Some(v) => format!("更新到 v{v}…"),
        None => "检查更新".into(),
    }
}

pub fn check_automatically(app: &AppHandle) {
    if !enabled(app) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            // A failed background check must not interrupt transcription or open a dialog.
            let _ = latest(&app).await;
            tokio::time::sleep(Duration::from_secs(24 * 60 * 60)).await;
        }
    });
}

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
    let result = updater
        .check()
        .await
        .map_err(|error| format!("无法检查更新：{error}"))?;
    let version = result.as_ref().map(|update| update.version.clone());
    let status = app.state::<Status>();
    *status.available.lock().unwrap() = version.clone();
    if let Some(item) = &status.item
        && item.is_enabled().unwrap_or(false)
    {
        let _ = item.set_text(tray_label(version.as_deref()));
    }
    let _ = app.emit_to("main", "update-available", version);
    Ok(result)
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    Ok(latest(&app).await?.map(|update| update.version))
}

#[tauri::command]
pub async fn install_update(app: AppHandle, version: String) -> Result<(), String> {
    let update = latest(&app)
        .await?
        .filter(|update| update.version == version)
        .ok_or("可用版本已变化，请重新检查更新。")?;
    install(&app, update).await
}

async fn install(app: &AppHandle, mut update: Update) -> Result<(), String> {
    let activity = app.state::<crate::Activity>();
    {
        let mut mode = activity.0.lock().unwrap();
        match *mode {
            "idle" => *mode = "update",
            "update" => return Err("正在安装更新，请稍候。".into()),
            _ => return Err("请在翻译结束后再安装更新。".into()),
        }
    }
    update.timeout = None;
    let result = update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|error| format!("安装更新失败：{error}"));
    *activity.0.lock().unwrap() = "idle";
    result
}

pub fn from_tray(app: &AppHandle, item: MenuItem<Wry>) {
    let _ = item.set_enabled(false);
    let _ = item.set_text("正在检查更新…");
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let dialog = || AsyncMessageDialog::new().set_title("听译 · 软件更新");
        let result = match latest(&app).await {
            Ok(Some(update)) => {
                let _ = item.set_text("等待确认更新…");
                let choice = dialog()
                    .set_description(format!(
                        "发现听译 v{}，现在下载并安装吗？安装时应用将退出并重新启动。",
                        update.version
                    ))
                    .set_buttons(MessageButtons::YesNo)
                    .show()
                    .await;
                if choice == MessageDialogResult::Yes {
                    let _ = item.set_text("正在下载安装更新…");
                    install(&app, update).await
                } else {
                    Ok(())
                }
            }
            Ok(None) => {
                dialog()
                    .set_description(format!(
                        "听译 v{} 已是最新版本。",
                        app.package_info().version
                    ))
                    .show()
                    .await;
                Ok(())
            }
            Err(error) => Err(error),
        };
        let label = tray_label(app.state::<Status>().available.lock().unwrap().as_deref());
        let _ = item.set_text(label);
        let _ = item.set_enabled(true);
        if let Err(error) = result {
            dialog()
                .set_level(MessageLevel::Error)
                .set_description(error)
                .show()
                .await;
        }
    });
}
