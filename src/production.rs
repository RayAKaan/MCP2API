//! Restricted process profile. Validate before any upstream launch.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
pub struct Service {
    pub admission: Semaphore,
    pub accepted: AtomicU64,
    pub rejected: AtomicU64,
    pub errors: AtomicU64,
    pub since: Instant,
}
impl Service {
    pub fn new() -> Self {
        Self {
            admission: Semaphore::new(32),
            accepted: 0.into(),
            rejected: 0.into(),
            errors: 0.into(),
            since: Instant::now(),
        }
    }
    pub fn metrics(&self) -> V {
        json!({"version":env!("CARGO_PKG_VERSION"),"uptime_seconds":self.since.elapsed().as_secs(),"admitted":self.accepted.load(Ordering::Relaxed),"overloaded":self.rejected.load(Ordering::Relaxed),"errors":self.errors.load(Ordering::Relaxed),"occupied":32-self.admission.available_permits()})
    }
}
pub fn pin(bin: &str) -> Result<String> {
    use std::io::Read;
    let mut reader = fs::File::open(bin)?;
    ensure!(reader.metadata()?.is_file(), "regular executable required");
    let mut h = Sha256::new();
    let mut buf = [0u8; 32768];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
pub fn validate(path: &Path, cfg: &Config, user: &str) -> Result<()> {
    ensure!(
        cfg!(all(target_os = "linux", target_arch = "x86_64")),
        "production target is Linux x86-64"
    );
    ensure!(
        path.is_absolute() && path.canonicalize()? == path,
        "absolute canonical profile required"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let uid = fs::metadata("/proc/self")?.uid();
        ensure!(uid != 0, "run as a non-root service user");
        for p in [path, path.parent().context("private directory required")?] {
            let m = fs::symlink_metadata(p)?;
            ensure!(
                m.uid() == uid && m.mode() & 0o077 == 0 && !m.is_symlink(),
                "profile and directory must be private and owned by service user"
            )
        }
        ensure!(
            fs::metadata(path)?.nlink() == 1,
            "profile must not be hard linked"
        );
        for suffix in [
            "audit.lock",
            "policy.lock",
            "receipts.jsonl",
            "receipts.previous",
        ] {
            let p = path.with_extension(suffix);
            if let Ok(m) = fs::symlink_metadata(p) {
                ensure!(
                    m.is_file() && m.uid() == uid && m.nlink() == 1,
                    "invalid profile sidecar"
                )
            }
        }
    }
    ensure!(
        user != "owner" && !user.is_empty() && cfg.scopes.get(user).is_some_and(|a| !a.is_empty()),
        "a named nonempty scope is required"
    );
    ensure!(
        !cfg.servers.is_empty() && cfg.limits.values().all(|n| (1..=8).contains(n)),
        "invalid server configuration"
    );
    ensure!(
        cfg.servers.len() <= 32
            && cfg.scopes[user]
                .iter()
                .all(|k| cfg.grants.contains_key(k) && cfg.reviewed.contains_key(k)),
        "incomplete scope or too many servers"
    );
    for (name, s) in &cfg.servers {
        ensure!(
            !name.is_empty()
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
            "invalid server name"
        );
        ensure!(
            !s.trusted_local && s.env.is_empty(),
            "unsandboxed process not allowed"
        );
        match (&s.command, &s.url) {
            (Some(bin), None) => ensure!(
                Path::new(bin).is_absolute() && cfg.pins.contains_key(name),
                "pin an absolute executable through grant"
            ),
            (None, Some(uri)) => {
                let u = reqwest::Url::parse(uri)?;
                ensure!(
                    u.scheme() == "https"
                        && u.username().is_empty()
                        && u.password().is_none()
                        && u.query().is_none()
                        && u.fragment().is_none(),
                    "HTTPS without inline secrets required"
                )
            }
            _ => bail!("invalid upstream"),
        }
    }
    Ok(())
}
impl Engine {
    pub async fn production(path: PathBuf, principal: String) -> Result<Self> {
        let token = std::env::var("MCP2API_TOKEN").context("missing service token")?;
        ensure!(
            token.len() >= 64 && token.len() <= 128 && token.bytes().all(|b| b.is_ascii_hexdigit()),
            "use a fresh hex token of 32 random bytes or more"
        );
        let _lease = audit::policy_lock(&path, false)?;
        validate(&path, &load(&path)?, &principal)?;
        let e = Self::create(path, principal, true).await?;
        ensure!(
            e.ready().await,
            "service cannot start with missing or stale grants"
        );
        Ok(e)
    }
    pub async fn ready(&self) -> bool {
        let Ok(_guard) = audit::policy_lock(&self.path, false) else {
            return false;
        };
        let Ok(cfg) = load(&self.path) else {
            return false;
        };
        if self.refresh_policy(&cfg, false).await.is_err() {
            return false;
        }
        let r = self.reg.read().await;
        if r.health.len() != cfg.servers.len()
            || r.health.values().any(|v| !v.starts_with("ready:"))
        {
            return false;
        }
        if self.strict {
            let Some(scope) = cfg.scopes.get(&self.principal) else {
                return false;
            };
            return scope.iter().all(|id| {
                r.entries.get(id).is_some_and(|e| {
                    read_only(&e.tool)
                        && cfg.grants.get(id) == Some(&e.rev)
                        && cfg.reviewed.get(id) == Some(&json!(e.tool))
                })
            });
        }
        true
    }
}
pub async fn shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut sig) = signal(SignalKind::terminate()) {
            tokio::select! {_=tokio::signal::ctrl_c()=>{},_=sig.recv()=>{}}
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
impl Default for Service {
    fn default() -> Self {
        Self::new()
    }
}
