#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod data;
mod decode;
mod engine;
mod models;
mod sense;
mod translate;
mod update;

use data::{Library, Record, Settings};
use serde_json::json;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{
    AppHandle, Emitter, Manager, State,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

struct Desktop {
    dir: PathBuf,
    models: PathBuf,
    runtime: PathBuf,
    data: Mutex<Library>,
    mode: Mutex<&'static str>,
    stop: AtomicBool,
    downloading: Mutex<HashSet<String>>,
    live_item: MenuItem<tauri::Wry>,
}

#[tauri::command]
fn get_state(app: AppHandle, desktop: State<Desktop>) -> serde_json::Value {
    let data = desktop.data.lock().unwrap();
    let mode = *desktop.mode.lock().unwrap();
    json!({
        "settings": data.settings, "history": data.history,
        "mode": if mode == "update" { "idle" } else { mode }, "modelDir": desktop.models,
        "models": models::list(&desktop.models), "version": app.package_info().version.to_string(),
        "updateEnabled": update::enabled(&app)
    })
}

#[tauri::command]
fn save_settings(desktop: State<Desktop>, settings: Settings) -> Result<(), String> {
    let langs = ["zh", "ja", "ko", "en"];
    if !(settings.source == "auto" || langs.contains(&settings.source.as_str()))
        || !langs.contains(&settings.target.as_str())
        || !models::supports_asr(&settings.asr, false)
        || !models::supports_asr(&settings.live_asr, true)
        || !matches!(settings.mt.as_str(), "hy" | "zhiyi")
        || !matches!(settings.device.as_str(), "cpu" | "vulkan")
        || !matches!(settings.format.as_str(), "srt" | "lrc")
        || !(16..=46).contains(&settings.font_size)
    {
        return Err("设置无效".into());
    }
    for lang in langs {
        settings.terms(lang)?;
    }
    let mut data = desktop.data.lock().unwrap();
    data.settings = settings;
    data.save(&desktop.dir)
}

#[tauri::command]
fn clear_history(desktop: State<Desktop>) -> Result<(), String> {
    let mut data = desktop.data.lock().unwrap();
    data.history.clear();
    data.save(&desktop.dir)
}

#[tauri::command]
async fn download_model(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    id: String,
) -> Result<(), String> {
    if !desktop.downloading.lock().unwrap().insert(id.clone()) {
        return Err("该模型正在下载".into());
    }
    let proxy = desktop.data.lock().unwrap().settings.use_proxy;
    let result = models::download(app, desktop.models.clone(), id.clone(), proxy).await;
    desktop.downloading.lock().unwrap().remove(&id);
    result
}

#[tauri::command]
async fn test_connection(desktop: State<'_, Desktop>) -> Result<String, String> {
    let proxy = desktop.data.lock().unwrap().settings.use_proxy;
    models::test_connection(proxy).await
}

#[tauri::command]
async fn choose_file() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .add_filter(
            "音频和视频",
            &[
                "mp3", "wav", "flac", "m4a", "ogg", "aac", "opus", "wma", "mp4", "mkv", "avi",
                "mov", "webm", "m4v", "wmv", "ts",
            ],
        )
        .pick_file()
        .await
        .map(|f| f.path().to_owned())
}

fn explorer(dir: &Path) -> Result<(), String> {
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("找不到本地目录".into());
    }
    Command::new("explorer.exe")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_models(desktop: State<Desktop>) -> Result<(), String> {
    explorer(&desktop.models)
}

#[tauri::command]
fn open_folder(path: PathBuf) -> Result<(), String> {
    explorer(path.parent().ok_or("找不到字幕目录")?)
}

fn status(
    app: &AppHandle,
    mode: &str,
    message: &str,
    progress: Option<f64>,
    error: bool,
    output: Option<&Path>,
) {
    let _ = app.emit_to(
        "main",
        "status",
        json!({
            "mode":mode, "message":message, "progress":progress, "error":error, "output":output
        }),
    );
}

fn show(app: &AppHandle, page: Option<&str>) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
    if let Some(page) = page {
        let _ = win.emit("navigate", page);
    }
}

fn start(app: AppHandle, input: Option<PathBuf>) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    let mut settings = desktop.data.lock().unwrap().settings.clone();
    if input.is_none() {
        settings.asr = settings.live_asr.clone();
    }
    models::path(&desktop.models, &settings.asr)?;
    if settings.target != settings.source {
        models::path(&desktop.models, &settings.mt)?;
    }
    let live = input.is_none();
    let mode = if live { "live" } else { "file" };
    {
        let mut current = desktop.mode.lock().unwrap();
        if *current == "update" {
            return Err("正在安装更新".into());
        }
        if *current != "idle" {
            return Err("已有翻译任务正在运行".into());
        }
        desktop.stop.store(false, Ordering::Relaxed);
        *current = mode;
    }
    status(&app, mode, "正在加载本地模型…", None, false, None);
    let _ = desktop.live_item.set_enabled(live);
    if live {
        let _ = desktop.live_item.set_text("关闭实时翻译");
        let _ = app
            .tray_by_id("tray")
            .unwrap()
            .set_tooltip(Some("听译 · 正在采集系统声音"));
    }
    std::thread::spawn(move || {
        let desktop = app.state::<Desktop>();
        let result = translate_media(&app, &desktop, &settings, input.as_deref());
        if live {
            let win = app.get_webview_window("captions").unwrap();
            let _ = win.hide();
            let _ = win.emit("caption", ());
            let _ = desktop.live_item.set_text("开启实时翻译");
            let _ = app.tray_by_id("tray").unwrap().set_tooltip(Some("听译"));
        }
        let _ = desktop.live_item.set_enabled(true);
        *desktop.mode.lock().unwrap() = "idle";
        match result {
            Ok(Some(output)) => {
                status(&app, "idle", "字幕已保存", Some(100.), false, Some(&output))
            }
            Ok(None) => status(&app, "idle", "已停止", None, false, None),
            Err(e) => {
                if live {
                    show(&app, Some("live"));
                }
                status(&app, "idle", &e, None, true, None);
            }
        }
    });
    Ok(())
}

fn translate_media(
    app: &AppHandle,
    desktop: &Desktop,
    settings: &Settings,
    input: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    let live = input.is_none();
    let win = app.get_webview_window("captions").unwrap();
    if live {
        if let Some(screen) = app
            .get_webview_window("main")
            .unwrap()
            .current_monitor()
            .map_err(|e| e.to_string())?
        {
            let area = screen.work_area();
            let w = (900. * screen.scale_factor()) as u32;
            let h = (208. * screen.scale_factor()) as u32;
            let size = tauri::PhysicalSize::new(w.min(area.size.width), h);
            let pos = tauri::PhysicalPosition::new(
                area.position.x + ((area.size.width - size.width) / 2) as i32,
                area.position.y + area.size.height as i32 - h as i32 - 42,
            );
            win.set_size(size).map_err(|e| e.to_string())?;
            win.set_position(pos).map_err(|e| e.to_string())?;
        }
        win.set_ignore_cursor_events(true)
            .map_err(|e| e.to_string())?;
        win.show().map_err(|e| e.to_string())?;
    }
    let lines = engine::run(
        &desktop.runtime,
        &desktop.models,
        input,
        settings,
        &desktop.stop,
        |line| {
            let _ = app.emit_to("main", "line", line);
            if live {
                let _ = win.emit("caption",json!({"line":line, "fontSize":settings.font_size,"bilingual":settings.bilingual}));
            }
        },
        |p| {
            if live {
                status(app, "live", "正在采集系统声音", None, false, None);
            } else {
                status(app, "file", "正在生成字幕…", p, false, None);
            }
        },
    )?;
    let output = if let Some(path) = input {
        if desktop.stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        Some(engine::export(path, settings, &lines)?)
    } else {
        None
    };
    if settings.save_history && !lines.is_empty() {
        let mut data = desktop.data.lock().unwrap();
        if data.settings.save_history {
            let title = input
                .and_then(Path::file_name)
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "实时字幕".into());
            data.history.insert(
                0,
                Record {
                    time: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_millis() as u64,
                    title,
                    output: output.clone(),
                    source: settings.source.clone(),
                    target: settings.target.clone(),
                    lines,
                },
            );
            data.history.truncate(20);
            if let Err(e) = data.save(&desktop.dir) {
                let _ = app.emit_to("main", "history-error", e);
            }
        }
    }
    Ok(output)
}

#[tauri::command]
fn start_file(app: AppHandle, path: PathBuf) -> Result<(), String> {
    start(app, Some(path))
}

#[tauri::command]
fn start_live(app: AppHandle) -> Result<(), String> {
    start(app, None)
}

#[tauri::command]
fn stop(desktop: State<Desktop>) {
    desktop.stop.store(true, Ordering::Relaxed);
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show(app, None)
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            let models = dir.join("models");
            std::fs::create_dir_all(&models)?;
            let library = Library::load(&dir)?;
            let item = |id, name| MenuItem::with_id(app, id, name, true, None::<&str>);
            let live_item = item("toggle", "开启实时翻译")?;
            let menu = Menu::with_items(
                app,
                &[
                    &item("file", "文件翻译")?,
                    &live_item,
                    &item("live", "实时字幕")?,
                    &item("history", "翻译历史")?,
                    &item("settings", "设置")?,
                    &item("quit", "退出听译")?,
                ],
            )?;
            app.manage(Desktop {
                dir,
                models,
                runtime: app.path().resource_dir()?.join("runtime"),
                data: Mutex::new(library),
                mode: Mutex::new("idle"),
                stop: AtomicBool::new(false),
                downloading: Mutex::new(HashSet::new()),
                live_item,
            });
            TrayIconBuilder::with_id("tray")
                .icon(tauri::include_image!("icons/tray.png"))
                .tooltip("听译")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "quit" => app.exit(0),
                    "toggle" => {
                        let desktop = app.state::<Desktop>();
                        if *desktop.mode.lock().unwrap() == "live" {
                            stop(desktop);
                        } else if let Err(e) = start_live(app.clone()) {
                            show(app, Some("settings"));
                            status(app, "idle", &e, None, true, None);
                        }
                    }
                    page => show(app, Some(page)),
                })
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        show(tray.app_handle(), None);
                    }
                })
                .build(app)?;

            // The main page immediately invokes get_state. Its dependencies must be ready first.
            let main = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main")
                .expect("main window configuration");
            tauri::WebviewWindowBuilder::from_config(app.handle(), main)?.build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            save_settings,
            clear_history,
            choose_file,
            open_models,
            open_folder,
            download_model,
            test_connection,
            start_file,
            start_live,
            stop,
            update::check_update,
            update::install_update
        ])
        .run(tauri::generate_context!())
        .expect("听译启动失败");
}
