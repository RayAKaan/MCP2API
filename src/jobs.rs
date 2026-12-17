//! Durable, opt-in local read workflows. Only explicit resume can repeat an unconfirmed read.
use super::*;
use std::io::Write;
fn store(path: &Path, v: &V) -> Result<()> {
    let dir = path.parent().context("job directory")?;
    let mut t = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut t, v)?;
    t.flush()?;
    t.as_file().sync_all()?;
    t.persist(path)?;
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}
fn read(path: &Path) -> Result<V> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn exclusive(dir: &Path) -> Result<fs::File> {
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"))?;
    f.try_lock().context("execution already active")?;
    Ok(f)
}
pub(crate) fn part(d: &Path, i: usize) -> PathBuf {
    d.join(format!("part-{i}.json"))
}
pub(crate) fn cached(d: &Path, i: usize) -> Result<Option<V>> {
    let p = part(d, i);
    if !p.exists() {
        return Ok(None);
    }
    let mut x = read(&p)?;
    ensure!(x["hash"] == digest(&x["value"]), "checkpoint corrupt");
    Ok(Some(x["value"].take()))
}
pub(crate) fn checkpoint(d: &Path, i: usize, v: &V) -> Result<()> {
    store(&part(d, i), &json!({"value":v,"hash":digest(v)}))
}
impl Engine {
    fn job_root(&self) -> PathBuf {
        self.path.with_extension("runs")
    }
    pub(crate) fn affected(&self, id: &str, rev: &str) -> Vec<String> {
        let mut ids = vec![];
        if let Ok(dirs) = fs::read_dir(self.job_root()) {
            for d in dirs.flatten() {
                if let Ok(man) = read(&d.path().join("plan.json"))
                    && man["plan"]["calls"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|c| c["id"] == id && c["revision"] != rev))
                {
                    ids.push(d.file_name().to_string_lossy().into_owned())
                }
            }
        }
        ids
    }
    pub async fn job(&self, mode: &str, mut args: V) -> Result<V> {
        ensure!(!self.strict, "durable jobs disabled");
        let _guard = audit::policy_lock(&self.path, false)?;
        let cfg = load(&self.path)?;
        let start = mode == "start";
        let id = if start {
            digest(&(
                SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
                std::process::id(),
                self.sequence
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            ))[..24]
                .to_owned()
        } else {
            args["execution"]
                .as_str()
                .context("execution ID required")?
                .to_owned()
        };
        ensure!(
            id.len() == 24 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid execution id"
        );
        let d = self.job_root().join(&id);
        let manifest = d.join("plan.json");
        let status = d.join("status.json");
        let mut p: Plan = if start {
            serde_json::from_value(args.take())?
        } else {
            let m = read(&manifest)?;
            ensure!(m["principal"] == self.principal, "access denied");
            serde_json::from_value(m["plan"].clone())?
        };
        ensure!(p.pages.is_none(), "durable plans use explicit page calls");
        let entries = self.prepare(&p, &cfg).await?;
        if start {
            for (c, e) in p.calls.iter_mut().zip(entries) {
                c.revision = Some(e.rev.clone())
            }
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.recursive(true).create(self.job_root())?;
            builder.recursive(false).create(&d)?;
            store(&manifest, &json!({"principal":self.principal,"plan":p}))?;
        }
        let state = if start {
            json!({"attempt":0,"history":[]})
        } else {
            read(&status)?
        };
        let lock = exclusive(&d);
        let active = lock.is_err();
        let phase = if state["state"] == "running" && !active {
            "interrupted"
        } else {
            state["state"].as_str().unwrap_or("new")
        };
        match mode {
            "status" | "result" | "part" | "cancel" => {
                if mode == "cancel" {
                    ensure!(phase == "running", "not running");
                    store(&d.join("cancel"), &json!(true))?;
                    return Ok(json!({"execution":id,"state":"cancel_requested"}));
                }
                if mode == "part" {
                    let i = args["index"].as_u64().context("index required")? as usize;
                    ensure!(i < p.calls.len(), "invalid index");
                    return cached(&d, i)?.context("part unavailable");
                }
                if mode == "result" {
                    ensure!(phase == "complete", "result incomplete");
                    return read(&d.join("result.json"));
                }
                let completed = (0..p.calls.len())
                    .filter(|i| part(&d, *i).exists())
                    .collect::<Vec<_>>();
                return Ok(
                    json!({"execution":id,"state":phase,"completed":completed,"total":p.calls.len(),"history":state["history"],"error":state["error"],"attempt":state["attempt"],"complete":phase=="complete"}),
                );
            }
            "resume" => {
                ensure!(
                    matches!(phase, "interrupted" | "failed" | "cancelled"),
                    "cannot resume"
                );
                ensure!(
                    args["confirm_repeat"] == true,
                    "confirm_repeat required for unconfirmed reads"
                )
            }
            "start" => {}
            _ => bail!("invalid workflow action"),
        }
        let lock = lock?;
        let attempt = state["attempt"].as_u64().unwrap_or(0) + 1;
        let mut events = state["history"].as_array().cloned().unwrap_or_default();
        if phase == "interrupted" {
            events.push(json!({"state":phase,"time":stamp()}))
        }
        events.push(json!({"state":"running","time":stamp()}));
        if d.join("cancel").exists() {
            fs::remove_file(d.join("cancel"))?
        }
        store(
            &status,
            &json!({"state":"running","attempt":attempt,"history":events}),
        )?;
        let e = self.clone();
        let handle = id.clone();
        tokio::spawn(async move {
            let _lock = lock;
            let r = e.execute_mode(p, false, Some(&d)).await;
            let result = r.and_then(|v| {
                store(&d.join("result.json"), &v).map(|_| v["receipt"]["id"].clone())
            });
            let end = if result.is_ok() {
                "complete"
            } else if d.join("cancel").exists() {
                "cancelled"
            } else {
                "failed"
            };
            events.push(json!({"state":end,"time":stamp(),"receipt":result.as_ref().ok()}));
            if let Err(err) = store(
                &status,
                &json!({"state":end,"history":events,"attempt":attempt,"error":result.err().map(|e|e.to_string())}),
            ) {
                eprintln!("job {handle} finalization failed: {err}")
            }
        });
        Ok(json!({"execution":id,"state":"running","attempt":attempt}))
    }
}
