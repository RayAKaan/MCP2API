pub mod audit;
mod capabilities;
pub mod compute;
mod contract;
pub mod group;
pub mod interface;
mod isolation;
mod jobs;
mod journal;
pub mod pipeline;
pub mod production;
mod schedule;
mod watch;
use anyhow::{Context, Result, bail, ensure};
use compute::{View, extract, view};
use futures::{StreamExt, stream};
use rmcp::{
    ClientLifecycleMode, ClientServiceExt, RoleClient,
    model::{CallToolRequestParams, ProtocolVersion, Tool},
    service::RunningService,
    transport::{
        StreamableHttpClientTransport, TokioChildProcess,
        streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap as Map,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    process::Command,
    sync::{Mutex, RwLock, Semaphore},
    time::timeout,
};
const MAX: usize = 16 * 1024 * 1024;
type Client = RunningService<RoleClient, watch::Watch>;
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env: Vec<String>,
    pub url: Option<String>,
    pub token_env: Option<String>,
    pub discover: bool,
    pub trusted_local: bool,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub servers: Map<String, Server>,
    pub grants: Map<String, String>,
    pub scopes: Map<String, Vec<String>>,
    pub transfers: Vec<Transfer>,
    pub limits: Map<String, usize>,
    pub reviewed: Map<String, V>,
    pub pins: Map<String, String>,
}
pub fn load(p: &Path) -> Result<Config> {
    let raw = fs::read(p).context("cannot read config")?;
    // Windows editors and PowerShell 5.1 often write a UTF-8 BOM. Accept one
    // leading BOM without modifying the file on disk.
    let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw);
    let cfg: Config = serde_json::from_slice(raw).context("invalid config")?;
    ensure!(
        cfg.servers.len() <= 64
            && cfg.servers.keys().all(|n| !n.is_empty()
                && n.len() <= 64
                && n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')),
        "invalid server name or count"
    );
    Ok(cfg)
}
pub fn save(p: &Path, c: &Config) -> Result<()> {
    let temp = p.with_extension(format!("new-{}", std::process::id()));
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(&temp)?;
    serde_json::to_writer_pretty(&mut f, c)?;
    f.sync_all()?;
    fs::rename(temp, p)?;
    Ok(())
}
pub fn digest<T: Serialize>(v: &T) -> String {
    format!("{:x}", Sha256::digest(serde_json::to_vec(v).unwrap()))
}
fn short(s: &str) -> &str {
    &s[..s.len().min(12)]
}
pub fn history(p: &Path) -> PathBuf {
    p.with_extension("receipts.jsonl")
}
fn stamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
/// Drain a child's stderr so it can neither block on a full pipe nor pollute
/// the JSON-RPC stream. The last lines are kept for startup diagnostics.
fn drain_stderr(
    stderr: tokio::process::ChildStderr,
) -> (
    std::sync::Arc<Mutex<std::collections::VecDeque<String>>>,
    tokio::task::JoinHandle<()>,
) {
    let tail = std::sync::Arc::new(Mutex::new(std::collections::VecDeque::new()));
    let keep = tail.clone();
    let task = tokio::spawn(async move {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let mut q = keep.lock().await;
            if q.len() == 8 {
                q.pop_front();
            }
            q.push_back(line.chars().take(300).collect());
        }
    });
    (tail, task)
}
async fn stderr_suffix(
    tail: &std::sync::Arc<Mutex<std::collections::VecDeque<String>>>,
    task: tokio::task::JoinHandle<()>,
) -> String {
    let _ = timeout(Duration::from_millis(300), task).await;
    let q = tail.lock().await;
    if q.is_empty() {
        String::new()
    } else {
        format!(
            "; stderr: {}",
            q.iter().cloned().collect::<Vec<_>>().join(" | ")
        )
    }
}
async fn connect(name: &str, s: &Server) -> Result<Client> {
    let lifecycle = if s.discover {
        ClientLifecycleMode::Discover {
            preferred_versions: vec![ProtocolVersion::V_2026_07_28],
        }
    } else {
        ClientLifecycleMode::Initialize
    };
    let client = match (&s.command, &s.url) {
        (Some(bin), None) => {
            let (cmd, _policy) = isolation::child(bin, s)?;
            let (t, stderr) = TokioChildProcess::builder(cmd)
                .stderr(std::process::Stdio::piped())
                .max_line_length(MAX)
                .spawn()
                .with_context(|| {
                    format!(
                        "cannot start upstream '{name}' ({bin}): executable not found or not runnable; check PATH or configure an absolute path"
                    )
                })?;
            let (tail, drain) = stderr
                .map(drain_stderr)
                .map(|(t, d)| (Some(t), Some(d)))
                .unwrap_or((None, None));
            match timeout(
                Duration::from_secs(10),
                watch::Watch::default().serve_with_lifecycle(t, lifecycle),
            )
            .await
            {
                Ok(Ok(c)) => c,
                Ok(Err(e)) => {
                    let extra = match (&tail, drain) {
                        (Some(t), Some(d)) => stderr_suffix(t, d).await,
                        _ => String::new(),
                    };
                    bail!("cannot initialize upstream '{name}' ({bin}): {e}{extra}")
                }
                Err(_) => {
                    let extra = match (&tail, drain) {
                        (Some(t), Some(d)) => stderr_suffix(t, d).await,
                        _ => String::new(),
                    };
                    bail!("upstream '{name}' ({bin}) did not answer initialize within 10s and was stopped{extra}")
                }
            }
        }
        (None, Some(uri)) => {
            let url = reqwest::Url::parse(uri)?;
            ensure!(
                url.scheme() == "https"
                    || (url.scheme() == "http"
                        && matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"))),
                "use HTTPS or loopback"
            );
            let mut cfg = StreamableHttpClientTransportConfig::with_uri(uri.clone())
                .max_json_response_size(MAX)
                .max_sse_event_size(MAX);
            if let Some(k) = &s.token_env {
                ensure!(
                    !k.eq_ignore_ascii_case("MCP2API_TOKEN"),
                    "reserved variable"
                );
                cfg = cfg.auth_header(std::env::var(k)?)
            }
            // Explicit ring provider for portable native builds. No post-quantum TLS.
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
            let http = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()?;
            match timeout(
                Duration::from_secs(10),
                watch::Watch::default().serve_with_lifecycle(
                    StreamableHttpClientTransport::with_client(http, cfg),
                    lifecycle,
                ),
            )
            .await
            {
                Ok(r) => r.with_context(|| format!("cannot initialize upstream '{name}' ({uri})"))?,
                Err(_) => bail!("upstream '{name}' ({uri}) did not answer initialize within 10s"),
            }
        }
        _ => bail!("choose command or URL"),
    };
    client
        .set_response_cache_config(rmcp::ClientCacheConfig::disabled())
        .await;
    Ok(client)
}
struct Entry {
    epoch: u64,
    route: capabilities::Route,
    tool: Tool,
    client: Arc<Client>,
    rev: String,
    server: String,
    input: jsonschema::Validator,
    output: Option<jsonschema::Validator>,
}
struct Registry {
    ttl: Duration,
    entries: Map<String, Arc<Entry>>,
    health: Map<String, String>,
    at: Instant,
    source: String,
}
async fn scan_existing(
    name: String,
    s: Server,
    existing: Option<Arc<Client>>,
    pin: Option<String>,
) -> Result<(Vec<(String, Arc<Entry>)>, Duration)> {
    let client = match existing {
        Some(c) => c,
        None => {
            if let (Some(expected), Some(bin)) = (pin, &s.command) {
                ensure!(production::pin(bin)? == expected, "executable changed")
            }
            Arc::new(connect(&name, &s).await?)
        }
    };
    let epoch = client.service().epoch();
    let mut ttl = Duration::from_secs(60);
    let tools = capabilities::discover(&client, &mut ttl).await?;
    ensure!(
        client.service().epoch() == epoch,
        "list changed during discovery"
    );
    ensure!(tools.len() <= 10000, "tool budget exceeded");
    // Identity uses the resolved executable, not the raw spelling, so a bare
    // name and an absolute path to the same executable agree. A different
    // resolved executable changes every revision and invalidates grants.
    let mut identity = s.clone();
    if let Some(bin) = identity.command.take() {
        identity.command = Some(isolation::identity(&bin));
    }
    let mut out = Vec::new();
    for (tool, route, meta) in tools {
        let rev = digest(&(&identity, &route, &meta, &tool));
        let id = format!("{}.{}", name, tool.name);
        let input = jsonschema::validator_for(&json!(&tool.input_schema))?;
        let output = tool
            .output_schema
            .as_ref()
            .map(|schema| jsonschema::validator_for(&json!(schema)))
            .transpose()?;
        out.push((
            id,
            Arc::new(Entry {
                epoch,
                route,
                tool,
                rev,
                server: name.clone(),
                client: client.clone(),
                input,
                output,
            }),
        ))
    }
    Ok((out, ttl))
}
#[derive(Clone)]
pub struct Engine {
    strict: bool,
    service: Arc<production::Service>,
    journal: journal::Journal,
    scheduler: Arc<schedule::Scheduler>,
    cpu: Arc<Semaphore>,
    path: PathBuf,
    reg: Arc<RwLock<Registry>>,
    refresh: Arc<Mutex<()>>,
    slots: Arc<Semaphore>,
    principal: String,
    sequence: Arc<std::sync::atomic::AtomicUsize>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    pub principal: String,
    pub source: String,
    pub destination: String,
    pub pointer: String,
    pub argument: String,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Call {
    #[serde(default)]
    pub bindings: Map<String, (usize, String)>,
    pub id: String,
    #[serde(default)]
    pub args: serde_json::Map<String, V>,
    pub revision: Option<String>,
    pub view: Option<View>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub pages: Option<pipeline::Pages>,
    #[serde(default)]
    pub serial: bool,
    pub calls: Vec<Call>,
    pub join: Option<[String; 2]>,
    pub combine: Option<View>,
    pub group: Option<group::Group>,
}
impl Plan {
    fn dependent(&self) -> bool {
        self.calls.iter().any(|c| !c.bindings.is_empty())
    }
    pub fn strategy(&self) -> &'static str {
        if self.group.is_some() {
            "group"
        } else if self.pages.is_some() {
            "pages"
        } else if self.serial {
            "serial"
        } else if self.dependent() {
            "dependent"
        } else if self.join.is_some() {
            "join"
        } else if self.combine.is_some() {
            "combine"
        } else if self.calls.len() > 1 {
            "parallel"
        } else if self.calls.iter().any(|c| c.view.is_some()) {
            "project"
        } else {
            "direct"
        }
    }
}
fn read_only(t: &Tool) -> bool {
    t.annotations
        .as_ref()
        .is_some_and(|a| a.read_only_hint == Some(true) && a.destructive_hint != Some(true))
}
impl Engine {
    pub fn scoped(mut self, principal: String) -> Self {
        self.principal = principal;
        self
    }
    fn permitted(&self, cfg: &Config, id: &str) -> bool {
        self.principal == "owner"
            || cfg
                .scopes
                .get(&self.principal)
                .is_some_and(|ops| ops.iter().any(|op| op == id))
    }

    pub async fn open(path: PathBuf) -> Result<Self> {
        Self::create(path, "owner".into(), false).await
    }
    async fn create(path: PathBuf, principal: String, strict: bool) -> Result<Self> {
        let e = Self {
            journal: journal::Journal::new(path.clone())?,
            scheduler: Default::default(),
            cpu: Arc::new(Semaphore::new(2)),
            path,
            reg: Arc::new(RwLock::new(Registry {
                ttl: Duration::from_secs(60),
                entries: Map::new(),
                health: Map::new(),
                at: Instant::now(),
                source: String::new(),
            })),
            refresh: Arc::new(Mutex::new(())),
            slots: Arc::new(Semaphore::new(8)),
            principal,
            strict,
            service: Arc::new(production::Service::new()),
            sequence: Default::default(),
        };
        e.sync(true).await?;
        Ok(e)
    }
    pub async fn sync(&self, force: bool) -> Result<()> {
        self.refresh_policy(&load(&self.path)?, force).await
    }
    async fn refresh_policy(&self, cfg: &Config, force: bool) -> Result<()> {
        if self.strict {
            production::validate(&self.path, cfg, &self.principal)?
        }
        let _lock = self.refresh.lock().await;
        let source = digest(&(&cfg.servers, &cfg.pins));
        let mut reg = Registry {
            ttl: Duration::from_secs(60),
            entries: Map::new(),
            health: Map::new(),
            at: Instant::now(),
            source,
        };
        let mut jobs = Vec::new();
        {
            let old = self.reg.read().await;
            if !force
                && old.source == reg.source
                && old.at.elapsed() < old.ttl
                && old.health.values().all(|x| x.starts_with("ready:"))
                && old.entries.values().all(|e| {
                    !e.client.is_closed()
                        && !e.client.is_transport_closed()
                        && e.epoch == e.client.service().epoch()
                })
            {
                return Ok(());
            }
            for (n, s) in cfg.servers.clone() {
                let existing = if old.source == reg.source {
                    old.entries
                        .values()
                        .find(|e| {
                            e.server == n
                                && !e.client.is_closed()
                                && !e.client.is_transport_closed()
                        })
                        .map(|e| e.client.clone())
                } else {
                    None
                };
                let pin = cfg.pins.get(&n).cloned();
                jobs.push(async move {
                    let result = timeout(
                        Duration::from_secs(12),
                        scan_existing(n.clone(), s, existing, pin),
                    )
                    .await;
                    (n, result)
                });
            }
        }
        let mut pending = stream::iter(jobs).buffer_unordered(8);
        while let Some((n, result)) = pending.next().await {
            match result {
                Ok(Ok((entries, ttl))) => {
                    reg.ttl = reg.ttl.min(ttl);
                    let mut uniq = std::collections::HashSet::new();
                    if entries.iter().any(|(k, _)| !uniq.insert(k)) {
                        reg.health.insert(n, "duplicate operation".into());
                        continue;
                    }
                    reg.health.insert(n, format!("ready: {}", entries.len()));
                    reg.entries.extend(entries);
                }
                Ok(Err(err)) => {
                    let msg = err.to_string();
                    let mut msg = msg.chars().take(160).collect::<String>();
                    if msg.to_lowercase().contains("tool budget exceeded") {
                        msg = "tool budget exceeded (max 10000)".to_string();
                    }
                    reg.health.insert(n, format!("unavailable: {msg}"));
                }
                Err(_) => {
                    reg.health
                        .insert(n, "unavailable: discovery timed out after 12s".into());
                }
            }
        }

        *self.reg.write().await = reg;
        Ok(())
    }
    async fn inspect(&self, id: &str) -> Result<V> {
        let _lock = audit::policy_lock(&self.path, false)?;
        let cfg = load(&self.path)?;
        self.refresh_policy(&cfg, false).await?;
        let r = self.reg.read().await;
        let e = r
            .entries
            .get(id)
            .with_context(|| format!("unknown tool id '{id}'; run 'mcp2api list'"))?;
        ensure!(
            self.permitted(&cfg, id),
            "principal is not authorized for '{id}'"
        );
        if cfg.grants.get(id) != Some(&e.rev) {
            bail!(
                "tool '{id}' has not been granted at its current revision {}; review with 'mcp2api list' then run 'mcp2api grant {id} {}'",
                short(&e.rev),
                e.rev
            )
        }
        ensure!(
            read_only(&e.tool),
            "operation '{id}' is not a read-only tool"
        );
        ensure!(
            e.epoch == e.client.service().epoch(),
            "upstream server restarted; retry"
        );
        Ok(json!({"id":id,"revision":e.rev,"allowed":true,"read":true,"tool":e.tool}))
    }
    pub async fn catalog(&self, admin: bool) -> Result<V> {
        let _lock = if admin {
            None
        } else {
            Some(audit::policy_lock(&self.path, false)?)
        };
        let cfg = load(&self.path)?;
        self.refresh_policy(&cfg, false).await?;
        let r = self.reg.read().await;
        ensure!(
            digest(&(&cfg.servers, &cfg.pins)) == r.source,
            "registry changed"
        );
        let mut list = Vec::new();
        for (id, e) in &r.entries {
            let allowed = read_only(&e.tool)
                && self.permitted(&cfg, id)
                && cfg.grants.get(id) == Some(&e.rev);
            if admin || allowed {
                let mut drift = V::Null;
                if admin
                    && let Some(before) = cfg.reviewed.get(id)
                    && cfg.grants.get(id) != Some(&e.rev)
                {
                    let after = json!(&e.tool);
                    let fields = ["inputSchema", "outputSchema", "annotations", "description"]
                        .into_iter()
                        .filter(|k| before[*k] != after[*k])
                        .collect::<Vec<_>>();
                    drift = json!({"changed":fields,"previous_required":before["inputSchema"]["required"],"required":after["inputSchema"]["required"],"affected_runs":self.affected(id,&e.rev),"action":"review and grant current revision"});
                }
                let mut info = json!({"id":id,"revision":e.rev,"read":read_only(&e.tool),"allowed":allowed,"tool":e.tool});
                if !drift.is_null() {
                    info["drift"] = drift
                }
                list.push(info)
            }
        }
        Ok(json!({"operations":list,"health":if admin{json!(r.health)}else{V::Null}}))
    }
    fn cap(cfg: &Config, e: &Entry) -> usize {
        cfg.limits.get(&e.server).copied().unwrap_or(4)
    }
    fn permit(cfg: &Config, user: &str, c: &Call, e: &Entry) -> Result<()> {
        ensure!(
            e.epoch == e.client.service().epoch(),
            "upstream server restarted; retry"
        );
        ensure!(
            read_only(&e.tool),
            "operation '{}' is not a read-only tool",
            c.id
        );
        ensure!(
            user == "owner" || cfg.scopes.get(user).is_some_and(|a| a.contains(&c.id)),
            "operation denied: principal '{user}' is not authorized for '{}'",
            c.id
        );
        match cfg.grants.get(&c.id) {
            None => bail!(
                "tool '{}' has not been granted; review it with 'mcp2api list' then run 'mcp2api grant {} <revision>'",
                c.id,
                c.id
            ),
            Some(g) if g != &e.rev => bail!(
                "tool '{}' changed since it was granted (revision mismatch: granted {}, current {}); review with 'mcp2api list' and grant the current revision",
                c.id,
                short(g),
                short(&e.rev)
            ),
            Some(_) => {}
        }
        if let Some(r) = &c.revision {
            ensure!(
                r == &e.rev,
                "requested revision does not match the current revision for '{}'; omit revision or use the value from 'mcp2api list'",
                c.id
            );
        }
        Ok(())
    }
    async fn prepare(&self, p: &Plan, cfg: &Config) -> Result<Vec<Arc<Entry>>> {
        self.refresh_policy(cfg, false).await?;
        let reg = self.reg.read().await;
        ensure!(
            digest(&(&cfg.servers, &cfg.pins)) == reg.source,
            "connections changed"
        );
        ensure!(
            (1..=20).contains(&p.calls.len()) && (p.join.is_none() || p.calls.len() == 2),
            "plan needs 1-20 calls, exactly two for joins"
        );
        if let Some(g) = &p.group {
            ensure!(
                p.calls.len() == 1
                    && p.calls[0].view.is_none()
                    && !p.dependent()
                    && p.pages.is_none()
                    && p.join.is_none()
                    && p.combine.is_none()
                    && !g.key.is_empty()
                    && !g.sum.is_empty()
                    && g.key != g.sum
                    && (1..=128).contains(&g.limit),
                "group needs one plain call, distinct fields, limit 1..128"
            );
        }
        let mut entries = vec![];
        for v in p
            .calls
            .iter()
            .filter_map(|c| c.view.as_ref())
            .chain(p.combine.iter())
        {
            ensure!(
                v.range.as_ref().is_none_or(|(_, lo, hi)| lo <= hi),
                "invalid range"
            );
            if let Some(a) = &v.aggregate {
                ensure!(
                    v.limit.is_none()
                        && v.fields.is_none()
                        && (a == "count" || a.strip_prefix("sum:").is_some_and(|k| !k.is_empty())),
                    "invalid aggregate or projection"
                )
            }
        }
        for (i, c) in p.calls.iter().enumerate() {
            let e = reg.entries.get(&c.id).context("operation unavailable")?;
            Self::permit(cfg, &self.principal, c, e)?;
            ensure!(
                (1..=8).contains(&Self::cap(cfg, e)),
                "server limit must be 1-8"
            );
            ensure!(
                e.input.is_valid(&V::Object(c.args.clone())),
                "invalid arguments"
            );
            for (key, (from, ptr)) in &c.bindings {
                ensure!(
                    *from < i && c.args.contains_key(key) && ptr.starts_with('/'),
                    "binding requires earlier source and typed placeholder"
                );
                ensure!(
                    cfg.transfers.iter().any(|t| t.principal == self.principal
                        && t.source == p.calls[*from].id
                        && t.destination == c.id
                        && t.argument == *key
                        && t.pointer == *ptr),
                    "transfer not authorized"
                )
            }
            ensure!(
                (p.join.is_none() && p.combine.is_none())
                    || c.view.as_ref().is_none_or(|v| v.aggregate.is_none()),
                "combined inputs must be arrays"
            );
            entries.push(e.clone())
        }
        if let Some(a) = &p.pages {
            ensure!(
                p.calls.len() == 1
                    && p.combine.is_none()
                    && !a.offset.is_empty()
                    && (1..=100000).contains(&a.size)
                    && (1..=1000000).contains(&a.total)
                    && a.total.div_ceil(a.size) <= 1000,
                "invalid page budget"
            );
            let c = &p.calls[0];
            ensure!(
                c.args.get(&a.offset) == Some(&json!(0))
                    && c.view.as_ref().is_some_and(pipeline::Reducer::supports),
                "offset starts at zero, use bounded top-k or aggregate"
            );
            ensure!(
                entries[0]
                    .tool
                    .input_schema
                    .get("properties")
                    .is_some_and(|v| v.get(&a.offset).is_some()),
                "offset not advertised"
            )
        }
        Ok(entries)
    }
    pub async fn preview(&self, p: &Plan) -> Result<V> {
        let _guard = audit::policy_lock(&self.path, false)?;
        let cfg = load(&self.path)?;
        let entries = self.prepare(p, &cfg).await?;
        let mut depth: Vec<usize> = vec![];
        let mut steps = vec![];
        for (i, (c, e)) in p.calls.iter().zip(&entries).enumerate() {
            let wave = if p.serial {
                i
            } else {
                c.bindings
                    .values()
                    .map(|(n, _)| depth[*n] + 1)
                    .max()
                    .unwrap_or(0)
            };
            depth.push(wave);
            steps.push(json!({"id":c.id,"revision":e.rev,"read":true,"wave":wave,"bindings":c.bindings,"history":self.scheduler.stats(&e.server,Self::cap(&cfg,e)),"processing":c.view.as_ref().map(|v|if pipeline::Reducer::supports(v)&&v.sort.is_some()&&v.limit.is_some_and(|n|n<=128)&&v.pointer.is_none(){"bounded top-k"}else{"view"})}))
        }
        let width = depth
            .iter()
            .map(|a| depth.iter().filter(|v| *v == a).count())
            .max()
            .unwrap()
            .min(8);
        Ok(
            json!({"strategy":p.strategy(),"calls":entries.len(),"requests":p.pages.as_ref().map_or(entries.len(),|a|a.total.div_ceil(a.size)),"concurrency":width,"steps":steps,"local_join":p.join,"combine":p.combine,"group":p.group,"memory_budget":MAX,"reason":if p.pages.is_some(){"one page at a time, verify each declared count"}else if p.serial{"explicit serial constraint"}else if width>1{"independent reads overlap within measured server limits"}else{"direct read or dependencies require order"},"estimates":"recent per-server observations only, unknown on cold start"}),
        )
    }
    async fn dispatch(
        &self,
        c: &Call,
        e: &Entry,
        cfg: &Config,
        progress: &audit::Progress,
        i: usize,
    ) -> Result<(V, usize)> {
        let mut ticket = self.scheduler.acquire(&e.server, Self::cap(cfg, e)).await?;
        let _slot = self.slots.acquire().await?;
        Self::permit(cfg, &self.principal, c, e)?;
        if !c.bindings.is_empty() || progress.paged {
            ensure!(
                e.input.is_valid(&V::Object(c.args.clone())),
                "invalid resolved arguments"
            )
        }
        let now = Instant::now();
        progress
            .started
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let result = timeout(Duration::from_secs(25), e.request(c)).await;
        let elapsed = now.elapsed().as_micros() as usize;
        progress
            .wait
            .fetch_add(elapsed, std::sync::atomic::Ordering::Relaxed);
        let mut raw = match result {
            Ok(Ok(v)) => v,
            err => {
                ticket.finish(false, 0, false, err.is_err());
                progress.note(json!({"step":i,"state":"unconfirmed","elapsed_us":elapsed}));
                bail!("upstream transport failed or timed out")
            }
        };
        progress
            .returned
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if raw["isError"] == true {
            let rate = raw["content"][0]["text"]
                .as_str()
                .is_some_and(|s| s.contains("429") || s.contains("rate limit"));
            ticket.finish(false, 0, rate, false);
            progress.note(json!({"step":i,"state":"tool_error"}));
            bail!("upstream tool failed")
        }
        if let Some(schema) = &e.output {
            ensure!(
                raw.get("structuredContent")
                    .is_some_and(|v| schema.is_valid(v)),
                "invalid output schema"
            )
        }
        let t = Instant::now();
        let encoded = serde_json::to_vec(&raw)?;
        let n = encoded.len();
        ensure!(n <= MAX, "result budget exceeded");
        let hash = format!("{:x}", Sha256::digest(&encoded));
        progress.encode.fetch_add(
            t.elapsed().as_micros() as usize,
            std::sync::atomic::Ordering::Relaxed,
        );
        progress.note(
            json!({"step":i,"state":"received","elapsed_us":elapsed,"bytes":n,"sha256":hash}),
        );
        ticket.finish(true, n, false, false);
        Ok((raw.take(), n))
    }
    async fn run(
        &self,
        p: &Plan,
        progress: &audit::Progress,
        cfg: &Config,
        job: Option<&Path>,
    ) -> Result<(V, usize)> {
        let t = Instant::now();
        let entries = self.prepare(p, cfg).await?;
        progress.auth.store(
            t.elapsed().as_micros() as usize,
            std::sync::atomic::Ordering::Relaxed,
        );
        if let Some(a) = &p.pages {
            let mut reducer = pipeline::Reducer::default();
            let mut bytes = 0;
            for offset in (0..a.total).step_by(a.size) {
                let mut c = p.calls[0].clone();
                c.args.insert(a.offset.clone(), json!(offset));
                let (raw, n) = self.dispatch(&c, &entries[0], cfg, progress, 0).await?;
                bytes += n;
                ensure!(bytes <= 512 * 1024 * 1024, "page byte budget exceeded");
                let count = a.size.min(a.total - offset);
                let s = c.view.unwrap();
                let t = Instant::now();
                let permit = self.cpu.clone().acquire_owned().await?;
                reducer = tokio::task::spawn_blocking(move || -> Result<_> {
                    let _permit = permit;
                    reducer.push(pipeline::take(raw)?, &s, count)?;
                    Ok(reducer)
                })
                .await??;
                progress.processing(t);
                progress.note(json!({"offset":offset,"validated":count}))
            }
            let (v, trace) = reducer.finish(p.calls[0].view.as_ref().unwrap())?;
            progress.note(trace);
            return Ok((v, bytes));
        }
        let mut parts = Vec::new();
        let mut bytes = 0;
        if p.calls.len() == 1 && job.is_none() && !p.serial {
            let (v, n) = self
                .dispatch(&p.calls[0], &entries[0], cfg, progress, 0)
                .await?;
            if p.group.is_none() && p.calls[0].view.is_none() && p.combine.is_none() {
                return Ok((v, n));
            }
            parts.push(v);
            bytes = n
        } else {
            let mut slots = vec![None; p.calls.len()];
            if let Some(dir) = job {
                for (i, slot) in slots.iter_mut().enumerate() {
                    if let Some(v) = jobs::cached(dir, i)? {
                        bytes += serde_json::to_vec(&v)?.len();
                        ensure!(bytes <= MAX, "checkpoint budget");
                        progress.note(json!({"step":i,"state":"restored","sha256":digest(&v)}));
                        *slot = Some(v)
                    }
                }
            }
            while slots.iter().any(Option::is_none) {
                if job.is_some_and(|d| d.join("cancel").exists()) {
                    bail!("cancelled")
                }
                let mut batch = vec![];
                for (i, c) in p.calls.iter().enumerate() {
                    if slots[i].is_some() || c.bindings.values().any(|(n, _)| slots[*n].is_none()) {
                        continue;
                    }
                    let mut resolved = c.clone();
                    for (k, (from, ptr)) in &c.bindings {
                        let v = slots[*from]
                            .as_ref()
                            .unwrap()
                            .pointer(ptr)
                            .context("missing bound value")?;
                        ensure!(
                            (v.is_boolean() || v.is_number() || v.is_string())
                                && v.to_string().len() <= 4096,
                            "binding must be bounded scalar"
                        );
                        resolved.args.insert(k.clone(), v.clone());
                    }
                    batch.push((i, resolved, entries[i].clone()));
                    if p.serial {
                        break;
                    }
                }
                let mut active =
                    stream::iter(batch)
                        .map(|(i, c, e)| async move {
                            (i, self.dispatch(&c, &e, cfg, progress, i).await)
                        })
                        .buffer_unordered(8);
                let mut failure = None;
                while let Some((i, r)) = active.next().await {
                    match r {
                        Ok((raw, n)) => {
                            bytes += n;
                            ensure!(bytes <= MAX, "workflow budget exceeded");
                            if let Some(d) = job {
                                jobs::checkpoint(d, i, &raw)?
                            }
                            slots[i] = Some(raw)
                        }
                        Err(e) => failure = Some(e),
                    }
                }
                if let Some(err) = failure {
                    return Err(err);
                }
            }
            parts = slots.into_iter().map(Option::unwrap).collect()
        }
        let t = Instant::now();
        let plan = p.clone();
        let (v, trace) = if bytes >= 65536 {
            let permit = self.cpu.clone().acquire_owned().await?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                pipeline::finish(parts, &plan)
            })
            .await??
        } else {
            pipeline::finish(parts, &plan)?
        };
        progress.processing(t);
        progress.note(trace);
        ensure!(
            serde_json::to_vec(&v)?.len() <= MAX,
            "output budget exceeded"
        );
        Ok((v, bytes))
    }
}
