mod demo;
use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use mcp2api::{Config, Engine, Server, history, interface, load, save};
use rmcp::ServiceExt;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

fn disposable_path(p: &std::path::Path) -> bool {
    let s = p.to_string_lossy().to_ascii_lowercase();
    [
        "\\temp\\",
        "/tmp/",
        "\\appdata\\local\\temp",
        "\\target\\release\\",
        "\\target\\debug\\",
        "_cargo_target",
    ]
    .iter()
    .any(|x| s.contains(x))
}

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[arg(long, global = true, default_value = "owner")]
    principal: String,
    #[command(subcommand)]
    action: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Run a verified, offline two-process example
    Demo,
    /// Serve a read-only sample tool on stdio
    SampleServer,
    /// Create a private empty configuration
    Init,
    /// Validate config and report upstream discovery/health
    Check,
    /// Show detected agent MCP config files (dry-run; no writes)
    Setup {
        /// Actually apply changes (requires --yes)
        #[arg(long)]
        apply: bool,
        /// Confirm apply
        #[arg(long)]
        yes: bool,
        /// Target agent id: opencode|claude-desktop|codex|cursor|vscode
        #[arg(long, default_value = "opencode")]
        agent: String,
        /// Explicit target config file (defaults to the agent's user-level path)
        #[arg(long)]
        target: Option<PathBuf>,
    },
    /// Restore a config file backup created by setup
    Restore {
        /// Confirm restore
        #[arg(long)]
        yes: bool,
        /// Restore even if the target changed after the backup was applied
        #[arg(long)]
        force: bool,
        /// Backup file to restore
        #[arg(long)]
        backup: Option<PathBuf>,
        /// Target config file path
        #[arg(long)]
        target: Option<PathBuf>,
    },
    /// Add a trusted stdio command after -- or an HTTP URL
    Connect {
        name: String,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        token_env: Option<String>,
        #[arg(long)]
        discover: bool,
        #[arg(long)]
        trusted_local: bool,
        #[arg(long)]
        env: Vec<String>,
        #[arg(last = true)]
        command: Vec<String>,
    },
    Remove {
        name: String,
    },
    /// Discover tools, including their schemas and revision hashes
    List,
    Status,
    /// Approve exactly the reviewed revision of a trusted operation
    Grant {
        id: String,
        revision: String,
    },
    Revoke {
        id: String,
    },
    Search {
        query: String,
    },
    Inspect {
        id: String,
    },
    Call {
        id: String,
        #[arg(default_value = "{}")]
        args: String,
        #[arg(long)]
        view: Option<String>,
    },
    Run {
        file: PathBuf,
    },
    Openapi,
    Logs,
    Receipt {
        id: String,
    },
    /// Serve MCP on stdin/stdout
    Mcp,
    /// Start the authenticated local HTTP API
    Serve {
        #[arg(long)]
        production: bool,
        #[arg(long, default_value_t = 8787)]
        port: u16,
    },
}
#[tokio::main(worker_threads = 4)]
async fn main() -> Result<()> {
    let Cli {
        config: p,
        principal,
        action,
    } = Cli::parse();
    use Action::*;
    if matches!(action, Demo) {
        return demo::demo().await;
    }
    if matches!(action, SampleServer) {
        return demo::server().await;
    }
    let p = match p {
        Some(p) => p,
        None => {
            let root = PathBuf::from(
                std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                    .context("specify --config")?,
            )
            .join(".mcp2api");
            if matches!(action, Init) {
                fs::create_dir_all(&root)?
            }
            root.join("config.json")
        }
    };
    let _mutation = if matches!(
        &action,
        Init | Connect { .. } | Remove { .. } | Revoke { .. } | Grant { .. }
    ) {
        Some(mcp2api::audit::policy_lock(&p, true)?)
    } else {
        None
    };
    match action {
        Init => {
            ensure!(!p.exists(), "config exists");
            save(&p, &Config::default())?;
            return Ok(());
        }
        Connect {
            name,
            url,
            token_env,
            discover,
            trusted_local,
            env,
            command,
        } => {
            ensure!(
                !name.is_empty()
                    && name.len() <= 64
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
                "bad name"
            );
            ensure!(
                url.is_some() == command.is_empty(),
                "provide either --url or -- command"
            );
            let mut cfg = load(&p)?;
            ensure!(!cfg.servers.contains_key(&name), "server already exists");
            let mut args = command.into_iter();
            cfg.servers.insert(
                name,
                Server {
                    command: args.next(),
                    args: args.collect(),
                    url,
                    token_env,
                    discover,
                    trusted_local,
                    env,
                },
            );
            save(&p, &cfg)?;
            return Ok(());
        }
        Remove { name } => {
            let mut cfg = load(&p)?;
            cfg.pins.remove(&name);
            cfg.servers.remove(&name).context("unknown server")?;
            cfg.grants
                .retain(|k, _| !k.starts_with(&format!("{name}.")));
            save(&p, &cfg)?;
            return Ok(());
        }
        Revoke { id } => {
            let mut cfg = load(&p)?;
            cfg.reviewed.remove(&id);
            cfg.grants.remove(&id).context("grant missing")?;
            save(&p, &cfg)?;
            return Ok(());
        }
        Receipt { ref id } => {
            if principal == "owner" {
                println!("{}", mcp2api::audit::find(&p, id)?);
                return Ok(());
            }
        }
        Logs => {
            ensure!(principal == "owner", "owner required");
            let h = history(&p);
            if h.exists() {
                print!("{}", fs::read_to_string(h)?)
            }
            return Ok(());
        }
        Check => {
            let e = Engine::open(p.clone()).await?.scoped(principal.clone());
            let cat = e.catalog(principal == "owner").await?;
            let ops = cat["operations"].as_array().cloned().unwrap_or_default();
            let health = cat.get("health").cloned().unwrap_or(json!({}));
            let allowed = ops.iter().filter(|o| o["allowed"] == true).count();
            let upstream_ready = health
                .as_object()
                .map(|m| {
                    !m.is_empty()
                        && m.values()
                            .all(|v| v.as_str().unwrap_or("").starts_with("ready:"))
                })
                .unwrap_or(false);
            let message = if health.as_object().is_none_or(|m| m.is_empty()) {
                "no upstream servers configured"
            } else if !upstream_ready {
                "upstream unavailable; see health for the server error"
            } else if ops.is_empty() {
                "upstream connected but no tools were discovered"
            } else if allowed == 0 {
                "upstream connected; tools discovered but none authorized - grant access before calling a tool (mcp2api grant <id> <revision>)"
            } else if allowed < ops.len() {
                "upstream connected; some discovered tools are authorized and callable"
            } else {
                "upstream connected; all discovered tools are authorized and callable"
            };
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &json!({"config":p,"health":health,"operations":ops.len(),"allowed":allowed,"callable":allowed,"ready":upstream_ready,"message":message})
                )?
            );
            return Ok(());
        }
        Setup {
            apply,
            yes,
            agent,
            target,
        } => {
            let home = PathBuf::from(
                std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                    .context("home dir not found")?,
            );
            let candidates: Vec<(&str, PathBuf, &str)> = vec![
                (
                    "opencode",
                    home.join(".config/opencode/opencode.json"),
                    "supported-auto-json",
                ),
                (
                    "claude-desktop",
                    std::env::var_os("APPDATA")
                        .map(PathBuf::from)
                        .unwrap_or(home.clone())
                        .join("Claude/claude_desktop_config.json"),
                    "manual",
                ),
                ("codex", home.join(".codex/config.toml"), "manual-toml"),
                ("cursor", home.join(".cursor/mcp.json"), "manual"),
                (
                    "vscode",
                    std::env::var_os("APPDATA")
                        .map(PathBuf::from)
                        .unwrap_or(home.clone())
                        .join("Code/User/mcp.json"),
                    "manual",
                ),
            ];
            let (_, default_path, _) = candidates
                .iter()
                .find(|(n, _, _)| *n == agent)
                .with_context(|| format!("unknown agent '{agent}'"))?
                .clone();
            let op = target.unwrap_or(default_path.clone());
            let scope = if op == default_path {
                "user-global"
            } else {
                "custom"
            };
            let mut found = vec![];
            for (name, path, mode) in &candidates {
                found.push(json!({"agent":name,"path":path,"detected":path.exists(),"mode":mode}));
            }
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("mcp2api"));
            let entry = json!({"type":"local","command":[exe.to_string_lossy(),"mcp","--config",p.to_string_lossy()],"enabled":true});
            let mut warnings = vec![];
            if disposable_path(&exe) {
                warnings.push("mcp2api executable is in a temporary/build directory; install it to a stable location before applying".to_string());
            }
            if disposable_path(&p) {
                warnings.push(
                    "configuration path is temporary; use a stable absolute path".to_string(),
                );
            }
            let proposal = json!({
                "action": if apply { "apply" } else { "dry-run" },
                "agent": agent,
                "target": op,
                "scope": scope,
                "target_exists": op.exists(),
                "config": p,
                "mcp2api_executable": exe,
                "entry": {"mcp2api": entry},
                "preview": {"add": {"mcp2api": entry}},
                "warnings": warnings,
                "detected_agents": found,
                "notes": [
                    "No files are changed unless --apply --yes is passed.",
                    "Auto-apply is implemented for OpenCode JSON only; for other agents add the shown mcp2api stdio command manually.",
                    "Use --target to point setup at an isolated workspace configuration for testing."
                ]
            });
            if apply {
                ensure!(yes, "pass --yes to confirm config changes");
                ensure!(
                    agent == "opencode",
                    "automatic apply currently supports --agent opencode only"
                );
                ensure!(
                    op.exists(),
                    "target config not found: {}; no changes made",
                    op.display()
                );
                let raw = fs::read_to_string(&op)?;
                let mut v: Value =
                    serde_json::from_str(&raw).context("target config is not valid JSON")?;
                let mcp = v
                    .as_object_mut()
                    .context("target config must be a JSON object")?
                    .entry("mcp")
                    .or_insert_with(|| json!({}));
                let mcp_obj = mcp.as_object_mut().context("mcp field must be an object")?;
                ensure!(
                    !mcp_obj.contains_key("mcp2api"),
                    "mcp2api entry already exists; no changes made"
                );
                let backup = op.with_extension("json.bak.mcp2api");
                let manifest = PathBuf::from(format!("{}.manifest.json", backup.to_string_lossy()));
                if !backup.exists() {
                    fs::write(&backup, &raw)?;
                }
                mcp_obj.insert("mcp2api".into(), entry);
                let pretty = serde_json::to_string_pretty(&v)? + "\n";
                let applied = mcp2api::digest(&pretty);
                let tmp = op.with_extension("json.tmp.mcp2api");
                fs::write(&tmp, &pretty)?;
                fs::rename(&tmp, &op)?;
                let check: Result<()> = (|| {
                    let now: Value = serde_json::from_str(&fs::read_to_string(&op)?)?;
                    ensure!(
                        now["mcp"]["mcp2api"]["command"][0] == v["mcp"]["mcp2api"]["command"][0],
                        "verification failed: mcp2api entry missing after write"
                    );
                    Ok(())
                })();
                if let Err(err) = check {
                    fs::write(&op, &raw)?;
                    return Err(err.context("apply verification failed; original file restored"));
                }
                fs::write(
                    &manifest,
                    serde_json::to_string_pretty(&json!({
                        "target": op,
                        "applied_sha256": applied,
                        "time": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
                    }))?,
                )?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({"applied":true,"agent":"opencode","target":op,"scope":scope,"backup":backup,"manifest":manifest,"entry":"mcp2api","note":"backup kept; use restore with --backup --target --yes to revert (refuses if the target changed after apply)"})
                    )?
                );
                return Ok(());
            }
            println!("{}", serde_json::to_string_pretty(&proposal)?);
            return Ok(());
        }
        Restore {
            yes,
            force,
            backup,
            target,
        } => {
            ensure!(yes, "pass --yes to confirm restore");
            let backup = backup.context("pass --backup <path>")?;
            let target = target.context("pass --target <path>")?;
            ensure!(backup.exists(), "backup not found");
            let raw = fs::read(&backup)?;
            if !force {
                let manifest = PathBuf::from(format!("{}.manifest.json", backup.to_string_lossy()));
                ensure!(
                    manifest.exists(),
                    "no manifest for this backup; pass --force to restore over the current target"
                );
                let m: Value = serde_json::from_slice(&fs::read(&manifest)?)?;
                ensure!(
                    m["target"].as_str().map(PathBuf::from) == Some(target.clone()),
                    "backup was created for a different target; pass --force to override"
                );
                let now = fs::read_to_string(&target)
                    .context("target is missing or not UTF-8; pass --force to restore anyway")?;
                ensure!(
                    mcp2api::digest(&now) == m["applied_sha256"].as_str().unwrap_or(""),
                    "target changed since the backup was applied; pass --force to overwrite"
                );
            }
            let tmp = target.with_extension("restore.tmp");
            fs::write(&tmp, &raw)?;
            fs::rename(&tmp, &target)?;
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &json!({"restored":true,"target":target,"backup":backup})
                )?
            );
            return Ok(());
        }
        _ => {}
    }
    if let Serve {
        production: true,
        port,
    } = &action
    {
        let e = Engine::production(p, principal).await?;
        return interface::http(e, *port, std::env::var("MCP2API_TOKEN")?).await;
    }
    let e = Engine::open(p.clone()).await?.scoped(principal.clone());
    let value=match action{
 List=>e.catalog(principal=="owner").await?,
 Receipt{id}=>e.receipt(&id).await?,
 Status=>e.catalog(true).await?["health"].clone(),
 Grant{id,revision}=>{
 let mut cfg=load(&p)?;
 let cat=e.catalog(true).await?;
 let ops=cat["operations"].as_array().cloned().unwrap_or_default();
 let Some(op)=ops.iter().find(|x|x["id"]==id) else {
   let health=cat.get("health").cloned().unwrap_or(json!({}));
   anyhow::bail!("tool '{id}' is not available; health={health}; run 'mcp2api list' to see discovered tool ids")
 };
 let current=op["revision"].as_str().unwrap_or("");
 anyhow::ensure!(current==revision,"revision mismatch for '{id}': current revision is {current}; review with 'mcp2api list' then grant that revision");
 anyhow::ensure!(op["read"]==true,"tool '{id}' is not a read-only tool");
 cfg.reviewed.insert(id.clone(),op["tool"].clone());
 if let Some((name,_))=id.split_once('.') && let Some(bin)=cfg.servers.get(name).and_then(|s|s.command.as_ref()).filter(|_|!cfg.servers[name].trusted_local){cfg.pins.insert(name.into(),mcp2api::production::pin(bin)?);}
 cfg.grants.insert(id,revision);save(&p,&cfg)?;return Ok(())},
 Search{query}=>interface::invoke(&e,"search",json!({"query":query})).await?,
 Inspect{id}=>interface::invoke(&e,"inspect",json!({"id":id})).await?,
 Call{id,args,view}=>interface::invoke(&e,"call",json!({"id":id,"args":serde_json::from_str::<Value>(&args)?,"view":view.map(|s|serde_json::from_str::<Value>(&s)).transpose()?})).await?,
 Run{file}=>interface::invoke(&e,"run",serde_json::from_slice(&fs::read(file)?)?).await?,
 Openapi=>interface::openapi(&e.catalog(false).await?),
 Serve{port,..}=>return interface::http(e,port,std::env::var("MCP2API_TOKEN").context("set MCP2API_TOKEN")?).await,
 Mcp=>{e.serve(rmcp::transport::stdio()).await?.waiting().await?;return Ok(())},
 _=>unreachable!()
 };
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}
