use super::*;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
pub fn policy_lock(path: &Path, exclusive: bool) -> Result<fs::File> {
    let lock = path.with_extension("policy.lock");
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock)
        .with_context(|| {
            format!(
                "cannot open {}; does the configuration directory exist? pass --config <path>",
                lock.display()
            )
        })?;
    if exclusive {
        f.lock()?
    } else {
        f.try_lock_shared().context("policy update in progress")?
    }
    Ok(f)
}
fn ledger(path: &Path) -> Result<fs::File> {
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path.with_extension("audit.lock"))?;
    f.lock()?;
    Ok(f)
}
pub(crate) fn append(path: &Path, data: &str) -> Result<()> {
    let _guard = ledger(path)?;
    let h = history(path);
    if h.metadata().is_ok_and(|m| m.len() > 4_194_304) {
        fs::rename(&h, h.with_extension("previous"))?
    }
    let mut o = fs::OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(h)?;
    f.write_all(data.as_bytes())?;
    f.sync_data()?;
    Ok(())
}
pub fn find(path: &Path, id: &str) -> Result<V> {
    let _guard = ledger(path)?;
    let h = history(path);
    for p in [h.clone(), h.with_extension("previous")] {
        if !p.exists() {
            continue;
        }
        let data = fs::read_to_string(p)?;
        for line in data.lines().rev() {
            let v: V = serde_json::from_str(line)?;
            if v["id"] == id {
                return Ok(v);
            }
        }
    }
    bail!("receipt unavailable")
}
#[derive(Default)]
pub(crate) struct Progress {
    pub started: AtomicUsize,
    pub auth: AtomicUsize,
    pub wait: AtomicUsize,
    pub encode: AtomicUsize,
    pub cpu: AtomicUsize,
    pub paged: bool,
    events: std::sync::Mutex<Vec<V>>,
    pub returned: AtomicUsize,
}
impl Progress {
    pub fn note(&self, v: V) {
        self.events.lock().unwrap().push(v)
    }
    pub fn processing(&self, t: Instant) {
        self.cpu
            .fetch_add(t.elapsed().as_micros() as usize, Ordering::Relaxed);
    }
}
impl Engine {
    pub async fn receipt(&self, id: &str) -> Result<V> {
        let _lease = policy_lock(&self.path, false)?;
        let r = find(&self.path, id)?;
        ensure!(r["principal"] == self.principal, "receipt unavailable");
        ensure!(r["state"] == "complete", "owner review required");
        self.sync(false).await?;
        let cfg = load(&self.path)?;
        let registry = self.reg.read().await;
        ensure!(
            digest(&(&cfg.servers, &cfg.pins)) == registry.source,
            "connections changed"
        );
        let mut revisions = Vec::new();
        for item in r["operations"].as_array().context("invalid receipt")? {
            let op = item.as_str().context("invalid receipt")?;
            ensure!(
                self.permitted(&cfg, op)
                    && registry
                        .entries
                        .get(op)
                        .is_some_and(|e| read_only(&e.tool) && cfg.grants.get(op) == Some(&e.rev)),
                "access revoked"
            );
            revisions.push(&cfg.grants[op]);
        }
        ensure!(
            r["approval"] == digest(&revisions),
            "receipt revision changed"
        );
        Ok(r)
    }
    pub async fn execute(&self, p: Plan) -> Result<V> {
        self.execute_mode(p, false, None).await
    }
    pub async fn execute_compact(&self, p: Plan) -> Result<V> {
        self.execute_mode(p, true, None).await
    }
    pub(crate) async fn execute_mode(
        &self,
        p: Plan,
        compact: bool,
        job: Option<&Path>,
    ) -> Result<V> {
        let start = Instant::now();
        let progress = Progress {
            paged: p.pages.is_some(),
            ..Default::default()
        };
        let _lease = policy_lock(&self.path, false)?;
        let id = digest(&(
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
            std::process::id(),
            self.sequence.fetch_add(1, Ordering::Relaxed),
        ))[..20]
            .to_string();
        let mut record = json!({"id":id,"time":stamp(),"principal":self.principal,"operations":p.calls.iter().map(|c|digest(&c.id)).collect::<Vec<_>>(),"state":"pending","ok":false});
        let policy = load(&self.path)?;
        if self.strict {
            production::validate(&self.path, &policy, &self.principal)?;
        }
        let pending = Instant::now();
        let batch = self
            .journal
            .write(&record)
            .await
            .context("pending journal failure")?;
        let journal = pending.elapsed().as_micros();
        let work = self.run(&p, &progress, &policy, job);
        let res = if let Some(dir) = job {
            tokio::select! {v=timeout(Duration::from_secs(600),work)=>v.unwrap_or_else(|_|Err(anyhow::anyhow!("deadline exceeded"))),
            _=async{while !dir.join("cancel").exists(){tokio::time::sleep(Duration::from_millis(50)).await}}=>Err(anyhow::anyhow!("cancelled"))}
        } else {
            timeout(Duration::from_secs(30), work)
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("deadline exceeded")))
        };
        let sent = progress.started.load(Ordering::Relaxed);
        let returned = progress.returned.load(Ordering::Relaxed);
        let state = if res.is_ok() {
            "complete"
        } else if sent == 0 {
            "refused"
        } else if returned < sent {
            "outcome_unknown"
        } else {
            "result_withheld"
        };
        record["state"] = json!(state);
        record["ok"] = json!(res.is_ok());
        record["attempted"] = json!(sent);
        record["returned"] = json!(returned);
        record["elapsed_us"] = json!(start.elapsed().as_micros());
        if let Ok((v, n)) = &res {
            record["operations"] = json!(p.calls.iter().map(|c| &c.id).collect::<Vec<_>>());
            record["approval"] = json!(digest(
                &p.calls
                    .iter()
                    .map(|c| policy.grants.get(&c.id))
                    .collect::<Vec<_>>()
            ));
            record["source_bytes"] = json!(n);
            record["result_bytes"] = json!(serde_json::to_vec(v)?.len());
            record["strategy"] = json!(p.strategy());
        }
        record["metrics"] = json!({"pending_us":journal,"pending_batch":batch,"prepare_us":progress.auth.load(Ordering::Relaxed),"upstream_total_us":progress.wait.load(Ordering::Relaxed),"processing_us":progress.cpu.load(Ordering::Relaxed),"encode_hash_us":progress.encode.load(Ordering::Relaxed)});
        record["coverage"] = json!({"requested":p.calls.len(),"complete":res.is_ok(),"basis":if p.pages.is_some(){"declared page counts"}else{"requested calls only"}});
        record["evidence"] = json!({"events":progress.events.into_inner().unwrap(),"plan_hash":digest(&p),"sources":p.calls.iter().enumerate().map(|(i,c)|json!({"step":i,"grant":policy.grants.get(&c.id),"input_hash":digest(&c.args),"view_hash":digest(&c.view),"operations":c.view.as_ref().map(|v|json!({"sort":v.sort,"descending":v.descending,"limit":v.limit,"filter_key":v.filter.as_ref().map(|x|&x.0),"unique":v.unique,"distinct":v.distinct,"aggregate":v.aggregate,"fields":v.fields,"range_key":v.range.as_ref().map(|x|&x.0),"expect":v.expect})),"depends":c.bindings.values().map(|(i,_)|i).collect::<Vec<_>>() })).collect::<Vec<_>>(),"join":p.join,"combine_hash":digest(&p.combine)});
        if self.strict {
            record["evidence"] =
                json!({"plan_hash":digest(&p),"event_hash":digest(&record["evidence"]["events"])});
        }
        let terminal = Instant::now();
        self.journal
            .write(&record)
            .await
            .with_context(|| format!("receipt {id} incomplete; do not retry automatically"))?;
        record["terminal_us"] = json!(terminal.elapsed().as_micros());
        record.as_object_mut().unwrap().remove("evidence");
        let (value, _) = res.map_err(|e| anyhow::anyhow!("{state} [{id}]: {e}"))?;
        let mut out = json!({"receipt":if compact{json!(id)}else{record}});
        out["result"] = value;
        Ok(out)
    }
}
