#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod core;

use serde_json::{Value, json};
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::menu::{AboutMetadata, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, ipc::Response};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_updater::UpdaterExt;

struct Started(u64);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
fn log(line: &str) {
    println!("{line}");
    // Installers restart the app without our environment, so an existing file in the home folder also switches the log on.
    let fallback = std::env::home_dir()
        .unwrap_or_default()
        .join("spike-shells.log");
    if let Some(p) = std::env::var_os("SPIKE_LOG")
        .map(std::path::PathBuf::from)
        .or_else(|| fallback.exists().then_some(fallback))
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
    {
        let _ = writeln!(f, "{} {line}", now());
    }
}

#[tauri::command(async)]
fn core_call(core: State<'_, core::Core>, method: String, params: Value) -> Result<Value, String> {
    core.call(&method, params).map(|r| r.0)
}

#[tauri::command(async)]
fn open2d(core: State<'_, core::Core>, path: String) -> Result<Response, String> {
    let (meta, blob) = core.call("bruker.open2d", json!({"path": path}))?;
    let mut m = meta.to_string().into_bytes();
    while m.len() % 4 != 0 {
        m.push(b' ');
    }
    let mut out = Vec::with_capacity(4 + m.len() + blob.len());
    out.extend_from_slice(&(m.len() as u32).to_le_bytes());
    out.extend_from_slice(&m);
    out.extend_from_slice(&blob);
    Ok(Response::new(out))
}

#[tauri::command(async)]
fn pick_folder(app: AppHandle) -> Option<String> {
    app.dialog()
        .file()
        .set_title("Open spectrum")
        .blocking_pick_folder()
        .map(|p| p.to_string())
}

#[tauri::command]
fn info(app: AppHandle, started: State<'_, Started>) -> Value {
    json!({"version": app.package_info().version.to_string(), "startedAt": started.0, "autoOpen": std::env::var("SPIKE_OPEN").ok(), "bench": std::env::var_os("SPIKE_BENCH").is_some()})
}

#[tauri::command]
fn ready(app: AppHandle, ms: f64) {
    log(&format!(
        "READY {ms} version {}",
        app.package_info().version
    ));
    if std::env::var_os("SPIKE_UPDATE_NOW").is_some() {
        check_for_updates(app);
    }
}

#[tauri::command]
fn note(text: String) {
    log(&text.chars().take(4000).collect::<String>());
}

fn check_for_updates(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let say = |text: String| {
            log(&format!("UPDATE {text}"));
            let _ = app.emit("shell-event", json!({"type": "update", "text": text}));
        };
        let work = async {
            let mut b = app.updater_builder();
            if let Ok(u) = std::env::var("SPIKE_UPDATE_URL") {
                b = b
                    .endpoints(vec![u.parse().map_err(|e| format!("{e}"))?])
                    .map_err(|e| e.to_string())?;
            }
            let Some(u) = b
                .build()
                .map_err(|e| e.to_string())?
                .check()
                .await
                .map_err(|e| e.to_string())?
            else {
                return Ok(false);
            };
            say(format!("Installing {}", u.version));
            u.download_and_install(|_, _| {}, || {})
                .await
                .map_err(|e| e.to_string())?;
            Ok::<_, String>(true)
        };
        match work.await {
            Ok(true) => app.restart(),
            Ok(false) => say(format!(
                "Version {} is up to date",
                app.package_info().version
            )),
            Err(e) => say(format!("Update failed: {e}")),
        }
    });
}

fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let item = |id: &str, label: &str, key: &str| {
        let b = MenuItemBuilder::with_id(id, label);
        (if key.is_empty() {
            b
        } else {
            b.accelerator(key)
        })
        .build(app)
    };
    let mut m = MenuBuilder::new(app);
    if cfg!(target_os = "macos") {
        m = m.item(
            &SubmenuBuilder::new(app, "Spike Tauri")
                .about(Some(AboutMetadata::default()))
                .separator()
                .hide()
                .quit()
                .build()?,
        );
    }
    let file = SubmenuBuilder::new(app, "&File")
        .item(&item("open", "Open Spectrum…", "CmdOrCtrl+O")?)
        .separator()
        .close_window()
        .build()?;
    let edit = SubmenuBuilder::new(app, "&Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let view = SubmenuBuilder::new(app, "&View")
        .item(&item("zoomIn", "Zoom In", "CmdOrCtrl+=")?)
        .item(&item("zoomOut", "Zoom Out", "CmdOrCtrl+-")?)
        .item(&item("fit", "Fit Spectrum", "CmdOrCtrl+0")?)
        .build()?;
    let tools = SubmenuBuilder::new(app, "&Tools")
        .item(&item("python", "Run Python", "CmdOrCtrl+Shift+Y")?)
        .item(&item("lsd", "Run LSD", "CmdOrCtrl+Shift+L")?)
        .build()?;
    let help = SubmenuBuilder::new(app, "&Help")
        .item(&item("update", "Check for Updates…", "")?)
        .build()?;
    m.items(&[&file, &edit, &view, &tools, &help]).build()
}

fn main() {
    let started = Started(now());
    let b = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(started)
        .invoke_handler(tauri::generate_handler![
            core_call,
            open2d,
            pick_folder,
            info,
            ready,
            note
        ])
        .menu(menu)
        .on_menu_event(|app, e| {
            log(&format!("MENU {}", e.id().as_ref()));
            match e.id().as_ref() {
                "update" => check_for_updates(app.clone()),
                id => drop(app.emit("shell-event", json!({"type": "menu", "id": id}))),
            }
        });
    #[cfg(feature = "webdriver")]
    let b = b.plugin(tauri_plugin_wdio_webdriver::init());
    b.setup(|app| {
        #[cfg(feature = "webdriver")]
        app.add_capability(r#"{"identifier": "webdriver", "windows": ["main"], "permissions": ["wdio-webdriver:default"]}"#)?;
        // Not tauri::process::current_binary: inside an AppImage that is the image file, not the program in it.
        let exe = std::env::var_os("SPIKE_CORE").map(Into::into).unwrap_or_else(|| {
            std::env::current_exe().unwrap_or_default().with_file_name(if cfg!(windows) { "spike-core.exe" } else { "spike-core" })
        });
        // Engines and the Python runtime travel inside the package.
        let bundle = app.path().resource_dir()?.join("bundle");
        let x = if cfg!(windows) { ".exe" } else { "" };
        for (var, file) in [("SPIKE_LSD", format!("engines/bin/lsd{x}")), ("SPIKE_PYTHON", if cfg!(windows) { "python/python.exe" } else { "python/bin/python3.14" }.into())] {
            if std::env::var_os(var).is_none() && bundle.join(&file).exists() {
                // Before any other thread reads the environment: the core starts below.
                unsafe { std::env::set_var(var, bundle.join(&file)) };
            }
        }
        let h = app.handle().clone();
        app.manage(core::Core::start(&exe, move |method, p| {
            if method == "lsd.progress" {
                let _ = h.emit("shell-event", json!({"type": "progress", "ms": p["ms"]}));
            }
        })?);
        WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
            .title("Shell spike").inner_size(1280.0, 860.0).min_inner_size(720.0, 480.0)
            .on_navigation(|u| u.scheme() == "tauri" || u.host_str() == Some("tauri.localhost"))
            .build()?;
        Ok(())
    })
    .run(tauri::generate_context!())
    .expect("the window could not start");
}
