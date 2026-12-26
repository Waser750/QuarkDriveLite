//! Local-only regressions. Control the order of replies without showing a native picker.
use super::*;
use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

struct Temp(PathBuf);

impl Temp {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "dirpick-{tag}-{}-{}", std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        for name in ["old", "current", "later"] {
            fs::create_dir(root.join(name)).unwrap();
        }
        Self(root)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn core(&self) -> Core {
        let c = Core::open_no_proxy(&self.0).unwrap();
        c.set_settings(json!({"downloadDir":self.path("old"),"theme":"light"})).unwrap();
        c
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[tokio::test]
async fn newer_picker_wins_even_if_first_returns_last() {
    let t = Temp::new("order");
    let c = t.core();
    let choice = DirectoryChoice::default();
    let (start, started) = tokio::sync::oneshot::channel();
    let (finish, finished) = tokio::sync::oneshot::channel();
    let first = choice.pick(async {
        start.send(()).unwrap();
        finished.await.unwrap();
        Some(t.path("later").into())
    });
    let second = async {
        started.await.unwrap();
        let result = choice.pick(async { Some(t.path("current").into()) }).await.unwrap();
        finish.send(()).unwrap();
        result
    };
    let (late, current) = tokio::join!(first, second);
    choice.save(&c, &current).await.expect("new selection was overwritten by late reply");
    assert_eq!(c.settings()["downloadDir"], json!(t.path("current")));
    assert!(late.unwrap().is_null());
}

#[tokio::test]
async fn saved_selection_cannot_be_replayed() {
    let t = Temp::new("replay");
    let c = t.core();
    let choice = DirectoryChoice::default();
    let picked = choice.pick(async { Some(t.path("current").into()) }).await.unwrap();
    choice.save(&c, &picked).await.unwrap();
    c.set_settings(json!({"downloadDir":t.path("later")})).unwrap();
    assert!(choice.save(&c, &picked).await.is_err());
    assert_eq!(c.settings()["downloadDir"], json!(t.path("later")));
}

#[tokio::test]
async fn unrelated_save_retires_abandoned_pick() {
    let t = Temp::new("abandon");
    let c = t.core();
    let choice = DirectoryChoice::default();
    let old = choice.pick(async { Some(t.path("later").into()) }).await.unwrap();
    choice.save(&c, &json!({"theme":"dark"})).await.unwrap();
    assert!(choice.save(&c, &old).await.is_err());
    assert_eq!(c.settings()["downloadDir"], json!(t.path("old")));
}

#[tokio::test]
async fn cancel_second_picker_keeps_first_preview() {
    let t = Temp::new("cancel");
    let c = t.core();
    let choice = DirectoryChoice::default();
    let selected = choice.pick(async { Some(t.path("current").into()) }).await.unwrap();
    assert!(choice.pick(async { None }).await.unwrap().is_null());
    choice.save(&c, &selected).await.unwrap();
    assert_eq!(c.settings()["downloadDir"], json!(t.path("current")));
}

#[cfg(windows)]
#[tokio::test]
async fn retry_same_preview_after_io_error() {
    use std::os::windows::fs::OpenOptionsExt;
    let t = Temp::new("retry");
    let c = t.core();
    let choice = DirectoryChoice::default();
    let mut args = choice.pick(async { Some(t.path("current").into()) }).await.unwrap();
    args["theme"] = json!("dark");
    let locked = fs::OpenOptions::new().read(true).share_mode(1).open(t.path("session.bin")).unwrap();
    assert!(choice.save(&c, &args).await.is_err());
    assert_eq!(c.settings()["downloadDir"], json!(t.path("old")));
    assert_eq!(c.settings()["theme"], "light");
    drop(locked);
    choice.save(&c, &args).await.unwrap();
    drop(c);
    let reopened = Core::open_no_proxy(&t.0).unwrap();
    assert_eq!(reopened.settings()["downloadDir"], json!(t.path("current")));
    assert_eq!(reopened.settings()["theme"], "dark");
}
