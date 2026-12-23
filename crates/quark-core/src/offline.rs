//! Account-scoped Quark cloud tasks. A verified, non-resident helper uses
//! qrypt's public driver. Never forward private targets to the UI.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Stdio},
    time::Instant,
};

const HELPER: &str = "b5d89eadafb1031366dc8833aae29fa191a045ea8a33542d93dbd67471c635e5";
pub(super) struct Grant {
    pub fid: String,
    pub issued: Instant,
    pub target: DownloadHandoff,
}
fn ioerr<T>(_: T) -> Error {
    Error::new("OFFLINE_HELPER", "离线任务组件未安装或不可用")
}
fn execute(input: Value) -> Result<Value> {
    let path = std::env::current_exe()
        .map_err(ioerr)?
        .with_file_name("qdl-offline.exe");
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        open.share_mode(1);
    }
    let mut file = open.open(&path).map_err(ioerr)?;
    let mut sha = Sha256::new();
    std::io::copy(&mut file, &mut sha).map_err(ioerr)?;
    if hex::encode(sha.finalize()) != HELPER {
        return Err(ioerr(()));
    }
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(ioerr)?;
    let write = child
        .stdin
        .take()
        .ok_or_else(|| ioerr(()))?
        .write_all(&serde_json::to_vec(&input).map_err(ioerr)?);
    let output = child.wait_with_output().map_err(ioerr)?;
    write.map_err(ioerr)?;
    if !output.status.success() {
        return Err(ioerr(()));
    }
    serde_json::from_slice(&output.stdout).map_err(ioerr)
}
impl Core {
    // A refresh after an expired or rejected URL must use the regular drive route.
    pub(super) fn take_offline_target(
        &self,
        generation: u64,
        fid: &str,
    ) -> Result<Option<DownloadHandoff>> {
        let mut st = self.lock_state();
        if st.session_generation != generation {
            return Err(Error::new("ABORTED", "账号已切换"));
        }
        if let Some(g) = &st.offline_grant {
            if g.issued.elapsed() >= Duration::from_secs(90) {
                st.offline_grant = None;
            } else if g.fid == fid {
                return Ok(st.offline_grant.take().map(|grant| grant.target));
            }
        }
        Ok(None)
    }
    // Stored in the existing encrypted, atomically replaced local session.
    // Keep only fields needed to resume polling, never the magnet, tokens or fetch URL.
    fn record_cloud(
        &self,
        generation: u64,
        owner: &str,
        p: &Value,
        out: &Value,
        new: bool,
    ) -> Result<bool> {
        if out["task"].as_str().is_none_or(str::is_empty) {
            return Ok(false);
        }
        self.update_in_session_if_changed(generation, |doc| {
            if new {
                let path: Vec<_> = p["dirPath"].as_array().into_iter().flatten()
                    .map(|f| json!({"name":f["name"],"fid":f["fid"],"dir":true})).collect();
                if path.is_empty() { return false; }
                let parent = out["parent"].as_str().filter(|s| !s.is_empty()).or(p["folder"].as_str());
                let name = p["title"].as_str().unwrap_or("离线任务").chars().take(512).collect::<String>();
                let record = json!({
                    "owner":owner, "task":out["task"], "state":out["state"], "percent":out["percent"],
                    "parent":parent, "root":out["root"], "name":name,
                    "size":p["selectedSize"].as_u64(), "count":p["selected"].as_array().map(Vec::len),
                    "dirPath":path, "createdAt":session::now_ms()
                });
                if !doc["offlineTasks"].is_array() { doc["offlineTasks"] = json!([]); }
                let items = doc["offlineTasks"].as_array_mut().unwrap();
                items.retain(|r| r["owner"] != owner || r["task"] != out["task"]);
                items.insert(0,record);
                return true;
            }
            // A late response must not recreate a forgotten task.
            let Some(items) = doc["offlineTasks"].as_array_mut() else { return false; };
            let Some(r) = items.iter_mut().find(|r| r["owner"] == owner && r["task"] == out["task"]) else {
                return false;
            };
            if r["state"] == out["state"] && r["percent"] == out["percent"] { return false; }
            r["state"] = out["state"].clone();
            r["percent"] = out["percent"].clone();
            true
        })
    }
    fn cloud_history(&self, generation: u64, owner: &str) -> Result<Value> {
        let st = self.lock_state();
        if generation != st.session_generation {
            return Err(Error::new("ABORTED", "账号已切换"));
        }
        let mut records = Vec::new();
        for item in st.document["offlineTasks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["owner"] == owner)
        {
            let mut r = item.clone();
            if let Some(obj) = r.as_object_mut() {
                obj.remove("owner");
                records.push(r)
            }
        }
        Ok(Value::Array(records))
    }
    pub(super) async fn offline(&self, method: &str, params: &Value) -> Result<Value> {
        let generation = self.request_generation(params)?;
        let owner = self
            .account_user_id()
            .map(|uid| format!("uid:{uid}"))
            .or_else(|| self.account_key())
            .ok_or_else(|| Error::new("NEED_LOGIN", "请扫码登录"))?;
        let op = match method {
            "offline.history" => return self.cloud_history(generation, &owner),
            "offline.forget" => {
                self.update_in_session_if_changed(generation, |doc| {
                    if let Some(items) = doc["offlineTasks"].as_array_mut() {
                        let n = items.len();
                        items.retain(|r| r["owner"] != owner || r["task"] != params["task"]);
                        return items.len() != n;
                    }
                    false
                })?;
                return Ok(Value::Null);
            }
            "offline.inspect" => "inspect",
            "offline.save" => "save",
            "offline.status" => "status",
            _ => return Err(Error::new("INVALID_ARG", "未知离线任务操作")),
        };
        let (cookie, jar) = {
            let st = self.lock_state();
            if st.session_generation != generation {
                return Err(Error::new("ABORTED", "账号已切换"));
            }
            let u =
                Url::parse("https://drive.quark.cn/1/clouddrive/offline/download/parse").unwrap();
            (
                session::cookie_header_for_url(&st.document, &u),
                json!({"cookies":st.document["cookies"]}),
            )
        };
        if cookie.is_empty() {
            return Err(Error::new("NEED_LOGIN", "请扫码登录"));
        }
        let req = json!({"op":op,"cookie":cookie,"magnet":params["magnet"],"folder":params["folder"],"confirm":params["confirm"],"accelerate":params["accelerate"],"task":params["task"],"parent":params["parent"],"root":params["root"],"largest":params["largest"],"manifest":params["manifest"],"selected":params["selected"]});
        let mut out = tokio::task::spawn_blocking(move || execute(req))
            .await
            .map_err(ioerr)??;
        self.ensure_session(generation)?;
        let private = out
            .as_object_mut()
            .ok_or_else(|| ioerr(()))?
            .remove("_target");
        if let Some(code) = out["error"].as_str() {
            if matches!(code, "bad_selection" | "selection_changed") {
                return Err(Error::new(
                    "SELECTION_CHANGED",
                    "文件清单已变化或选项无效，请重新解析。未提交任务。",
                ));
            }
            return Err(Error::new("OFFLINE", &format!("离线任务未完成 ({code})")));
        }
        if op == "status" || (op == "save" && params["dirPath"].is_array()) {
            let result = self.record_cloud(generation, &owner, params, &out, op == "save");
            out["historySaved"] = json!(result.is_ok_and(|changed| op != "save" || changed));
        }
        out["accelerated"] = json!(false);
        if let Some(grant) = private {
            let fid = grant["fid"].as_str().ok_or_else(|| ioerr(()))?;
            let Ok(url) = Url::parse(grant["url"].as_str().unwrap_or("")) else {
                return Ok(out);
            };
            if !download_destination_allowed(&url)
                || url.scheme() != "https"
                || fid.is_empty()
                || out["files"][0]["remote_id"] != fid
                || op != "save"
                || params["accelerate"] != true
            {
                return Ok(out);
            }
            out["accelerated"] = json!(true);
            let target = DownloadHandoff {
                url: url.to_string(),
                cookie_snapshot: jar,
                size: grant["size"].as_u64(),
                md5: None,
                headers: vec![
                    ("Referer".into(), "https://pan.quark.cn/".into()),
                    (
                        "User-Agent".into(),
                        grant["ua"].as_str().unwrap_or(USER_AGENT).into(),
                    ),
                ],
            };
            let mut st = self.lock_state();
            if st.session_generation != generation {
                return Err(Error::new("ABORTED", "账号已切换"));
            }
            st.offline_grant = Some(Grant {
                fid: fid.into(),
                target,
                issued: Instant::now(),
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn cloud_progress_survives_restart_without_private_inputs() {
        let tmp = tempfile::tempdir().unwrap();
        let owner = "uid:example";
        let p = json!({"dirPath":[{"name":"资料","fid":"42"}],"folder":"42","selected":[0],
            "title":"样本","selectedSize":200,"magnet":"private-marker"});
        let mut out = json!({"task":"one","state":"queued","percent":0,"root":"dir",
            "_target":{"url":"private-marker"},"files":[{"name":"private-marker"}]});
        {
            let c = Core::open_no_proxy(tmp.path()).unwrap();
            let g = c.session_generation();
            assert!(c.record_cloud(g, owner, &p, &out, true).unwrap());
            out["state"] = json!("running");
            out["percent"] = json!(42.5);
            assert!(c.record_cloud(g, owner, &Value::Null, &out, false).unwrap());
            assert!(!c.record_cloud(g, owner, &Value::Null, &out, false).unwrap());
        }
        let c = Core::open_no_proxy(tmp.path()).unwrap();
        let g = c.session_generation();
        assert_eq!(c.cloud_history(g, "uid:other").unwrap(), json!([]));
        assert!(c.cloud_history(g + 1, owner).is_err());
        let h = c.cloud_history(g, owner).unwrap();
        assert_eq!(h.as_array().unwrap().len(), 1);
        assert_eq!(h[0]["percent"], 42.5);
        assert_eq!(h[0]["state"], "running");
        assert_eq!(h[0]["parent"], "42");
        assert_eq!(h[0]["root"], "dir");
        assert_eq!(h[0]["dirPath"][0]["name"], "资料");
        assert!(!h.to_string().contains("private-marker"));
        assert!(h[0].get("owner").is_none());
        c.update_in_session_if_changed(g, |doc| {
            doc["offlineTasks"] = json!([]);
            true
        })
        .unwrap();
        assert!(!c.record_cloud(g, owner, &p, &out, false).unwrap());
        assert_eq!(c.cloud_history(g, owner).unwrap(), json!([]));
    }
    fn grant(age: u64) -> Grant {
        Grant {
            fid: "only".into(),
            issued: Instant::now() - Duration::from_secs(age),
            target: DownloadHandoff::new("https://example.org/", vec![], None, None),
        }
    }
    #[tokio::test]
    async fn offline_target_is_file_scoped_and_consumed_once() {
        let tmp = tempfile::tempdir().unwrap();
        let c = Core::open_no_proxy(tmp.path()).unwrap();
        let g = c.session_generation();
        c.lock_state().offline_grant = Some(grant(0));
        assert!(c.take_offline_target(g, "different").unwrap().is_none());
        assert!(c.take_offline_target(g, "only").unwrap().is_some());
        assert!(c.take_offline_target(g, "only").unwrap().is_none());
        c.lock_state().offline_grant = Some(grant(91));
        assert!(c.take_offline_target(g, "only").unwrap().is_none());
        assert!(c.lock_state().offline_grant.is_none());
    }
    #[tokio::test]
    async fn logout_invalidates_offline_target() {
        let tmp = tempfile::tempdir().unwrap();
        let c = Core::open_no_proxy(tmp.path()).unwrap();
        let g = c.session_generation();
        c.lock_state().offline_grant = Some(grant(0));
        c.call("auth.logout", Value::Null).await.unwrap();
        assert!(c.take_offline_target(g, "only").is_err());
        assert!(c
            .take_offline_target(c.session_generation(), "only")
            .unwrap()
            .is_none());
    }
}
