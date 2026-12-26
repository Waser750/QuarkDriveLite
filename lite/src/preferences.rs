use super::{invalid, Core, Result};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Mutex};

// Only a native picker result can supply a new path. Preview never writes the profile.
#[derive(Default)]
pub struct DirectoryChoice(Mutex<Selection>, tokio::sync::Mutex<()>);

#[derive(Default)]
struct Selection {
    generation: u64,
    path: Option<PathBuf>,
}

impl DirectoryChoice {
    fn state(&self) -> Result<std::sync::MutexGuard<'_, Selection>> {
        self.0.lock().map_err(|_| invalid("请重新选择下载目录"))
    }

    // The native dialog can outlive the settings panel that opened it.
    pub async fn pick(
        &self, picker: impl std::future::Future<Output = Option<rfd::FileHandle>>,
    ) -> Result<Value> {
        let id = {
            let mut s = self.state()?;
            s.generation = s.generation.wrapping_add(1);
            s.generation
        };
        let dir = picker.await;
        let mut s = self.state()?;
        if s.generation != id { return Ok(Value::Null); }
        let Some(dir) = dir else { return Ok(Value::Null) };
        let path = dir.path();
        let label = path.to_str().ok_or(invalid("无法表示此路径，请另选文件夹"))?;
        s.path = Some(path.to_owned());
        Ok(json!({"downloadDir":label}))
    }

    pub async fn save(&self, core: &Core, p: &Value) -> Result<()> {
        let _saving = self.1.lock().await;
        let mut patch = json!({
            "theme": p["theme"],
            "downloadSegments": p["downloadSegments"],
            "smartDirect": p["smartDirect"]
        });
        if let Some(n) = p["downloadConcurrency"].as_u64() {
            patch["downloadConcurrency"] = json!(n.clamp(1, 5));
        }
        let (id, selected) = {
            let s = self.state()?;
            (s.generation, s.path.clone())
        };
        if let Some(value) = p.get("downloadDir") {
            let dir = selected.ok_or(invalid("请重新选择下载目录"))?;
            if dir.to_str() != value.as_str() || !dir.is_absolute() || !dir.is_dir() {
                return Err(invalid("下载目录已变化，请重新选择"));
            }
            patch["downloadDir"] = value.clone();
        }
        core.call("settings.set", patch).await?;
        // Consume a preview only on success. Keep a newer or retryable choice.
        let mut s = self.state()?;
        if s.generation == id {
            s.generation = s.generation.wrapping_add(1);
            s.path = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::{SystemTime, UNIX_EPOCH}};

    #[tokio::test]
    async fn cancel_keeps_download_dir() {
        let root = std::env::temp_dir().join(format!("prefs-test-{}-{}", std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let original = root.join("one");
        let other = root.join("two");
        fs::create_dir(&original).unwrap();
        fs::create_dir(&other).unwrap();
        let c = Core::open_no_proxy(&root).unwrap();
        c.set_settings(json!({"downloadDir":original,"theme":"light"})).unwrap();
        let choice = DirectoryChoice::default();
        let suggestion = choice.pick(async { Some(other.clone().into()) }).await.unwrap();
        assert_eq!(suggestion["downloadDir"], json!(other));
        assert!(choice.pick(async { None }).await.unwrap().is_null());
        drop(c);
        let c = Core::open_no_proxy(&root).unwrap();
        assert_eq!(c.settings()["downloadDir"], json!(original));
        // A later settings dialog with no pick must not commit the canceled directory.
        choice.save(&c, &json!({"theme":"dark"})).await.unwrap();
        assert_eq!(c.settings()["downloadDir"], json!(original));
        assert_eq!(c.settings()["theme"], "dark");
        let new_choice = DirectoryChoice::default();
        assert!(new_choice.save(&c, &suggestion).await.is_err());
        let picked = new_choice.pick(async { Some(other.clone().into()) }).await.unwrap();
        assert!(new_choice.save(&c, &json!({"downloadDir":original,"theme":"light"})).await.is_err());
        fs::remove_dir(&other).unwrap();
        assert!(new_choice.save(&c, &picked).await.is_err());
        assert_eq!(c.settings()["theme"], "dark");
        assert_eq!(c.settings()["downloadDir"], json!(original));
        fs::create_dir(&other).unwrap();
        new_choice.save(&c, &json!({"downloadDir":other,"theme":"light","smartDirect":false})).await.unwrap();
        drop(c);
        let c = Core::open_no_proxy(&root).unwrap();
        assert_eq!(c.settings()["downloadDir"], json!(other));
        assert_eq!(c.settings()["theme"], "light");
        assert_eq!(c.settings()["smartDirect"], false);
        drop(c);
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
#[path = "review.rs"]
mod review;
