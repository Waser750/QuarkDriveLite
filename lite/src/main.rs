#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod launch;
mod preferences;
mod preview;
mod window_layout;
use quark_core::{Core, Error, Result};
use quark_transfer::TransferManager;
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};
use tauri::Manager;

struct Drive {
    admission: Admission,
    directory: preferences::DirectoryChoice,
    submitting: tokio::sync::Mutex<()>,
    inbox: std::sync::Arc<launch::Inbox>,
    core: Core,
    queue: TransferManager,
    closing: AtomicBool,
    _lock: fs::File,
}

// A picker or scan does not hold the lock. Only operations that have
// already entered the queue are allowed to finish during a close attempt.
#[derive(Default)]
struct Admission {
    generation: AtomicU64,
    writers: tokio::sync::RwLock<()>,
}

impl Admission {
    fn ticket(&self) -> Result<u64> {
        let _guard = self.writers.try_read().map_err(|_| invalid("正在退出"))?;
        Ok(self.generation.load(Ordering::Acquire))
    }

    fn enter(&self, ticket: u64, closing: &AtomicBool) -> Result<tokio::sync::RwLockReadGuard<'_, ()>> {
        let guard = self.writers.try_read().map_err(|_| invalid("正在退出"))?;
        if closing.load(Ordering::Acquire) || self.generation.load(Ordering::Acquire) != ticket {
            return Err(invalid("已取消退出前准备的操作，请重新选择"));
        }
        Ok(guard)
    }

    fn freeze(&self) -> Option<tokio::sync::RwLockWriteGuard<'_, ()>> {
        // A busy queue defers shutdown, but must still retire old preparations.
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.writers.try_write().ok()
    }
}

#[test]
fn deferred_shutdown_retires_other_pending_requests() {
    let admission = Admission::default();
    let closing = AtomicBool::new(false);
    let old = admission.ticket().unwrap();
    let writing = admission.enter(old, &closing).unwrap();
    closing.store(true, Ordering::Release);
    assert!(admission.freeze().is_none());
    closing.store(false, Ordering::Release);
    drop(writing);
    assert!(admission.enter(old, &closing).is_err());
    let next = admission.ticket().unwrap();
    assert!(admission.enter(next, &closing).is_ok());
}

#[test]
fn late_work_cannot_cross_shutdown_and_return() {
    let admission = Admission::default();
    let closing = AtomicBool::new(false);
    let ticket = admission.ticket().unwrap();
    closing.store(true, Ordering::Release);
    assert!(admission.enter(ticket, &closing).is_err());
    let freeze = admission.freeze().unwrap();
    assert!(admission.ticket().is_err());
    drop(freeze);
    closing.store(false, Ordering::Release);
    assert!(admission.enter(ticket, &closing).is_err());
    let next = admission.ticket().unwrap();
    assert!(admission.enter(next, &closing).is_ok());
}

#[test]
fn admission_and_final_flush_do_not_overlap() {
    let admission = Admission::default();
    let closing = AtomicBool::new(false);
    let ticket = admission.ticket().unwrap();
    let uploading = admission.enter(ticket, &closing).unwrap();
    let downloading = admission.enter(ticket, &closing).unwrap();
    assert!(admission.freeze().is_none());
    drop(uploading);
    assert!(admission.freeze().is_none());
    drop(downloading);
    assert!(admission.freeze().is_some());
}
fn invalid(s: &str) -> Error {
    Error::new("INVALID_ARG", s)
}
fn smart_preference(s: &Value) -> bool {
    s["smartDirect"].as_bool().or_else(|| s["autoRoute"].as_bool()).unwrap_or(true)
}

#[test]
fn preference_migration() {
    assert!(smart_preference(&json!({})));
    assert!(!smart_preference(&json!({"autoRoute":false})));
    assert!(smart_preference(&json!({"autoRoute":false,"smartDirect":true})));
    assert!(!smart_preference(&json!({"autoRoute":true,"smartDirect":false})));
}

fn prefs(c: &Core) -> Value {
    let s = c.settings();
    json!({"theme":s["theme"],"downloadDir":s["downloadDir"],"smartDirect":smart_preference(&s),"downloadSegments":s["downloadSegments"],"downloadConcurrency":s["downloadConcurrency"]})
}
fn apply_route(c: &Core) {
    c.use_smart_direct(prefs(c)["smartDirect"] == true);
}

#[test]
fn network_mode_survives_restart() {
    let profile = std::env::temp_dir().join(format!("route-test-{}-{:?}",
        std::process::id(), std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&profile).unwrap();
    {
        let legacy = Core::open(&profile).unwrap();
        legacy.set_settings(json!({"autoRoute":false})).unwrap();
    }
    for expected in [false, true, false] {
        let core = Core::open(&profile).unwrap();
        apply_route(&core);
        assert_eq!(core.is_no_proxy(), expected);
        assert_eq!(core.download_route(), Some(expected));
        core.set_settings(json!({"smartDirect":!expected})).unwrap();
        apply_route(&core);
        assert_eq!(core.is_no_proxy(), !expected);
        assert_eq!(core.download_route(), Some(!expected));
        core.set_settings(json!({"theme":"dark"})).unwrap();
    }
    fs::remove_dir_all(profile).unwrap();
}

fn title_bar_theme(window: &tauri::WebviewWindow, mode: &Value) {
    let theme = match mode.as_str() {
        Some("dark") => Some(tauri::Theme::Dark),
        Some("light") => Some(tauri::Theme::Light),
        _ => None,
    };
    let _ = window.set_theme(theme);
}
fn tasks(q: &TransferManager) -> Value {
    let mut v = q.snapshot();
    if let Some(items) = v.as_array_mut() {
        items.retain(|x| x["accountMatch"] == true);
    }
    v
}
async fn download(d: &Drive, p: &Value, ticket: u64) -> Result<Value> {
    let gen = d.core.session_generation();
    if let Some(expected) = p["_expectedSessionGeneration"].as_u64() {
        d.core.ensure_session(expected)?;
    }
    let picks = p["items"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or(invalid("请先选择文件"))?;
    let mut todo = vec![(picks.clone(), Vec::<String>::new())];
    let mut files = Vec::new();
    let mut visited = std::collections::HashSet::new();
    while let Some((items, dirs)) = todo.pop() {
        d.core.ensure_session(gen)?;
        for f in items {
            let fid = f["fid"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or(invalid("文件暂未就绪"))?
                .to_owned();
            if !visited.insert(fid.clone()) {
                continue;
            }
            if visited.len() > 10000 || dirs.len() > 64 {
                return Err(invalid("文件过多或层级过深，请分批下载"));
            }
            if f["dir"] == true {
                if d.admission.ticket()? != ticket || d.closing.load(Ordering::Acquire) {
                    return Err(invalid("已取消退出前的目录扫描，请重新选择"));
                }
                let list = d
                    .core
                    .call(
                        "fs.listAll",
                        json!({"pdirFid":fid,"_expectedSessionGeneration":gen}),
                    )
                    .await?;
                if list["truncated"] == true {
                    return Err(invalid("目录过大，请分批下载"));
                }
                let mut next = dirs.clone();
                next.push(f["name"].as_str().unwrap_or("文件夹").to_owned());
                todo.push((
                    list["list"]
                        .as_array()
                        .ok_or(invalid("目录读取失败"))?
                        .clone(),
                    next,
                ));
            } else {
                files.push((f, dirs.clone()))
            }
        }
    }
    if files.is_empty() {
        return Err(invalid("所选目录里没有文件"));
    }
    let vals = |key: &str| {
        files
            .iter()
            .map(|(v, _)| v[key].clone())
            .collect::<Vec<_>>()
    };
    let _writing = d.admission.enter(ticket, &d.closing)?;
    d.queue.call("transfer.download",json!({"fids":vals("fid"),"names":vals("name"),"sizes":vals("size"),"relDirs":files.iter().map(|(_,dir)|dir).collect::<Vec<_>>(),"_expectedSessionGeneration":gen})).await
}

// Wait for this save only. Never replay a submission after an ambiguous response.
async fn import_share(d: &Drive, p: Value) -> Result<Value> {
    let _guard = d
        .submitting
        .try_lock()
        .map_err(|_| invalid("正在保存，请稍候"))?;
    let gen = p["_expectedSessionGeneration"]
        .as_u64()
        .ok_or(invalid("请重新打开分享"))?;
    d.core.ensure_session(gen)?;
    if d.closing.load(Ordering::Acquire)
        || p["confirm"] != true
        || p.get("saveAll").is_some()
        || p["fidList"].as_array().is_none_or(Vec::is_empty)
        || p["toPdirFid"].as_str().is_none_or(|s| s.trim().is_empty())
    {
        return Err(invalid("请确认转存文件和目标文件夹"));
    }
    let saved = d.core.call("share.save", p).await?;
    let mut ids = saved["savedFids"].clone();
    if saved["done"] != true {
        let task = saved["taskId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or(invalid("未收到转存任务编号"))?;
        let completion = d.core.call("fs.waitTask", json!({
            "taskIds":[task],"timeout":45000,"interval":saved["tqGap"].as_u64().unwrap_or(500).clamp(500,3000),
            "_expectedSessionGeneration":gen
        })).await?;
        let entry = completion["entries"]
            .as_array()
            .and_then(|a| a.iter().find(|e| e["taskId"] == task && e["done"] == true))
            .ok_or(invalid("无法确认转存结果"))?;
        let new_ids = &entry["raw"]["save_as"]["save_as_top_fids"];
        if new_ids.is_array() {
            ids = new_ids.clone();
        }
    }
    d.core.ensure_session(gen)?;
    Ok(json!({"done":true,"savedFids":ids}))
}

async fn dispatch(d: &Drive, m: &str, p: Value) -> Result<Value> {
    let c = &d.core;
    let q = &d.queue;
    // Existing previews are read-only. Interrupting a seek while the user is
    // deciding whether to return would tear down playback even if they stay.
    match m {
        "previewRead" => return c.read_original_preview(&p).await,
        "previewClose" => {
            let id = p["token"].as_str().ok_or(invalid("预览已关闭"))?;
            c.close_original_preview(Some(id));
            return Ok(Value::Null);
        }
        _ => {}
    }
    let ticket = d.admission.ticket()?;
    if d.closing.load(Ordering::Acquire) {
        return Err(invalid("正在退出"));
    }
    match m {
        "previewOpen" => {
            let (token, size) = c.open_original_preview(&p["file"]).await?;
            if d.closing.load(Ordering::Acquire) || d.admission.ticket().ok() != Some(ticket) {
                c.close_original_preview(Some(&token));
                return Err(invalid("正在退出"));
            }
            Ok(json!({"token":token,"size":size,"url":format!("http://preview.localhost/{token}")}))
        }
        "share.parse" | "share.detail" => c.call(m, p).await,
        "share.token" => {
            let gen = c.session_generation();
            let mut info = c.call(m, p).await?;
            c.ensure_session(gen)?;
            info["generation"] = json!(gen);
            Ok(info)
        }
        "share.save" => import_share(d, p).await,
        "nextOpen" => {
            let inbox = d.inbox.clone();
            tokio::task::spawn_blocking(move || inbox.take())
                .await
                .map_err(|_| invalid("读取外部任务失败"))
        }
        "auth.status" | "auth.verify" | "auth.qrStart" | "auth.qrPoll" | "auth.qrCancel"
        | "auth.getUserInfo" | "auth.quota" | "fs.list" | "fs.search" | "fs.mkdir"
        | "fs.rename" | "fs.move" | "fs.copy" | "fs.remove" | "fs.info" | "recycle.list"
        | "recycle.recover" | "fs.waitTask" | "offline.inspect" | "offline.history"
        | "offline.forget" | "offline.status" => c.call(m, p).await,
        "offline.save" => {
            let _saving = d
                .submitting
                .try_lock()
                .map_err(|_| invalid("请等待当前离线任务提交完成"))?;
            if d.closing.load(Ordering::Acquire)
                || p["manifest"].as_str().is_none_or(|s| s.len() != 64)
                || p["selected"]
                    .as_array()
                    .is_none_or(|v| v.is_empty() || v.len() > 10000)
                || p["dirPath"]
                    .as_array()
                    .and_then(|v| v.last())
                    .is_none_or(|v| v["fid"] != p["folder"])
            {
                return Err(invalid("请重新选择文件和保存位置"));
            }
            c.call(m, p).await
        }
        "auth.logout" => {
            c.close_original_preview(None);
            let _saving = d.submitting.lock().await;
            q.pause_all().await?;
            q.flush_pending().await?;
            c.call(m, json!({})).await
        }
        "prefs" => Ok(prefs(c)),
        "settings" => {
            let before = prefs(c);
            d.directory.save(c, &p).await?;
            if before["smartDirect"] != prefs(c)["smartDirect"] {
                apply_route(c);
                q.notify_network_changed()
            }
            Ok(prefs(c))
        }
        "pickDir" => {
            let picker = rfd::AsyncFileDialog::new()
                .set_title("选择下载位置")
                .pick_folder();
            d.directory.pick(picker).await
        }
        "openDir" => {
            let path = if let Some(id) = p["id"].as_str() {
                let all = tasks(q);
                let item = all
                    .as_array()
                    .and_then(|v| v.iter().find(|x| x["id"] == id))
                    .ok_or(invalid("任务已移除"))?;
                item["localPath"]
                    .as_str()
                    .and_then(|x| std::path::Path::new(x).parent())
                    .map(PathBuf::from)
                    .ok_or(invalid("找不到所在目录"))?
            } else {
                PathBuf::from(prefs(c)["downloadDir"].as_str().unwrap_or(""))
            };
            if !path.is_absolute() || !path.is_dir() {
                return Err(invalid("目录不存在"));
            }
            std::process::Command::new("explorer.exe")
                .arg(path)
                .spawn()
                .map_err(|_| invalid("无法打开目录"))?;
            Ok(Value::Null)
        }
        "upload" => {
            let gen = c.session_generation();
            let pick = rfd::AsyncFileDialog::new();
            let files = if p["folder"] == true {
                pick.pick_folder().await.map(|x| vec![x])
            } else {
                pick.pick_files().await
            };
            let Some(files) = files else {
                return Ok(Value::Null);
            };
            let _writing = d.admission.enter(ticket, &d.closing)?;
            q.call("transfer.upload",json!({"localPaths":files.iter().map(|f|f.path()).collect::<Vec<_>>(),"pdirFid":p["pdirFid"],"_expectedSessionGeneration":gen})).await
        }
        "download" => download(d, &p, ticket).await,
        "tasks" => Ok(tasks(q)),
        "transfer.pause" | "transfer.cancel" | "transfer.resume" | "transfer.retry"
        | "transfer.clear" => {
            let _writing = d.admission.enter(ticket, &d.closing)?;
            if !tasks(q)
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x["id"] == p["id"]))
            {
                return Err(invalid("找不到当前账号的任务"));
            }
            if m == "transfer.clear" {
                q.call(m, json!({"ids":[p["id"]]})).await
            } else {
                q.call(m, json!({"id":p["id"]})).await
            }
        }
        _ => Err(invalid("未知操作")),
    }
}

#[tauri::command]
async fn drive(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Drive>,
    method: String,
    params: Value,
) -> std::result::Result<Value, Value> {
    let result = dispatch(&state, &method, params).await.map_err(|e| {
        let msg = if e.message.contains("://") || e.message.len() > 320 {
            "请求失败，请稍后重试"
        } else {
            &e.message
        };
        json!({"code":e.code,"message":msg})
    })?;
    if method == "settings" {
        title_bar_theme(&window, &result["theme"]);
    }
    Ok(result)
}

// Both steps matter even when pause itself reports a persistence error.
async fn shutdown_code(
    queue: &TransferManager,
    closing: &AtomicBool,
    confirm_discard: impl std::future::Future<Output = bool>,
) -> Option<i32> {
    let paused = queue.pause_all().await;
    let saved = queue.flush_pending().await;
    if paused.is_ok() && saved.is_ok() {
        return Some(0);
    }
    if confirm_discard.await {
        return Some(1);
    }
    closing.store(false, Ordering::Release);
    None
}

#[cfg(windows)]
#[tokio::test]
async fn queue_flush_error_must_not_mean_success() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = std::env::temp_dir().join(format!("flush-test-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();
    let file = root.join("transfer-tasks.json");
    fs::write(&file, b"[]").unwrap();
    let queue = TransferManager::open(Core::open_no_proxy(&root).unwrap()).unwrap();
    let closing = AtomicBool::new(true);
    let locked = fs::OpenOptions::new().read(true).share_mode(1).open(&file).unwrap();
    assert!(queue.flush_pending().await.is_err());
    assert_eq!(shutdown_code(&queue, &closing, async { false }).await, None);
    assert!(!closing.swap(true, Ordering::AcqRel));
    assert_eq!(shutdown_code(&queue, &closing, async { true }).await, Some(1));
    assert!(closing.load(Ordering::Acquire));
    drop(locked);
    assert_eq!(shutdown_code(&queue, &closing, async { panic!("unexpected warning") }).await, Some(0));
    assert_eq!(fs::read(&file).unwrap(), b"[]");
    drop(queue);
    fs::remove_dir_all(root).unwrap();
}

fn main() {
    let inbox = std::sync::Arc::new(launch::Inbox::default());
    inbox.push(
        &std::env::args_os()
            .map(|v| v.to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
    );
    let forwarded = inbox.clone();
    let builder = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("preview", preview::serve)
        .plugin(tauri_plugin_single_instance::init(move |app, args, _| {
            forwarded.push(&args);
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .invoke_handler(tauri::generate_handler![drive])
        .setup(move |app| {
            let profile = app.path().app_local_data_dir()?.join("drive");
            fs::create_dir_all(&profile)?;
            let lock = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(profile.join("run.lock"))?;
            fs2::FileExt::try_lock_exclusive(&lock)?;
            let core = Core::open(&profile).map_err(|e| std::io::Error::other(e.message))?;
            if let Some(window) = app.get_webview_window("main") {
                title_bar_theme(&window, &core.settings()["theme"]);
            }
            // Keep the minimal preset's other features off, including clipboard detection.
            if core.settings()["shareLinksEnabled"] != true {
                let updated = core
                    .set_settings(json!({"shareLinksEnabled":true,"clipboardShareDetect":false}))
                    .map_err(|e| std::io::Error::other(e.message))?;
                if updated["shareLinksEnabled"] != true {
                    return Err(std::io::Error::other("无法启用分享转存").into());
                }
            }
            apply_route(&core);
            let queue = TransferManager::open(core.clone())
                .map_err(|e| std::io::Error::other(e.message))?;
            let refresh = core.clone();
            tauri::async_runtime::spawn(async move {
                let scheduler = quark_core::KeepaliveScheduler::new();
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(300)).await;
                    let _ = scheduler.tick(&refresh).await;
                }
            });
            app.manage(Drive {
                admission: Admission::default(),
                directory: preferences::DirectoryChoice::default(),
                submitting: tokio::sync::Mutex::new(()),
                inbox,
                core,
                queue,
                closing: AtomicBool::new(false),
                _lock: lock,
            });
            if let Some(window) = app.get_webview_window("main") {
                let memory = window_layout::Memory::load(profile.join("window.json"));
                memory.restore(&window);
                app.manage(memory);
                window.show()?;
            }
            Ok(())
        })
        .on_window_event(|win, event| {
            if win.label() == "main" && matches!(event, tauri::WindowEvent::Resized(_)) {
                if let Some(memory) = win.try_state::<window_layout::Memory>() {
                    memory.observe(win);
                }
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let d = win.state::<Drive>();
                if d.closing.swap(true, Ordering::AcqRel) {
                    return;
                }
                if let Some(memory) = win.try_state::<window_layout::Memory>() {
                    memory.observe(win);
                    if let Err(err) = memory.save() {
                        eprintln!("窗口大小保存失败: {}", err.kind());
                    }
                }
                let handle = win.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    let d = handle.state::<Drive>();
                    let _saving = d.submitting.lock().await;
                    // A queue mutation already entered the manager. Keep the app
                    // open instead of racing its write or waiting indefinitely.
                    let Some(_frozen) = d.admission.freeze() else {
                        rfd::AsyncMessageDialog::new()
                            .set_title("任务仍在更新")
                            .set_description("正在添加或更新传输任务，本次未退出。请稍后再关闭窗口。")
                            .show().await;
                        d.closing.store(false, Ordering::Release);
                        return;
                    };
                    let confirm = async {
                        let result = rfd::AsyncMessageDialog::new()
                            .set_level(rfd::MessageLevel::Warning)
                            .set_title("传输进度可能未保存")
                            .set_description("暂停任务或写入进度失败。要返回程序检查磁盘空间和权限吗？\n选“是”或“取消”返回，选“否”仍然退出，可能丢失未保存的进度。")
                            .set_buttons(rfd::MessageButtons::YesNoCancel)
                            .show().await;
                        matches!(result, rfd::MessageDialogResult::No)
                    };
                    if let Some(code) = shutdown_code(&d.queue, &d.closing, confirm).await {
                        d.core.close_original_preview(None);
                        handle.exit(code);
                    }
                });
            }
        });
    if let Err(e) = builder.run(tauri::generate_context!()) {
        let _ = rfd::MessageDialog::new()
            .set_title("Quark Drive Lite")
            .set_description(format!("启动失败，请检查本地登录目录及 WebView2。\n{e}"))
            .show();
    }
}
