mod demo;
use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use mcp2api::{Config, Engine, Server, history, interface, load, save};
use rmcp::ServiceExt;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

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
    },
    /// Restore a config file backup created by setup
    Restore {
        /// Confirm restore
        #[arg(long)]
        yes: bool,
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
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &json!({"config":p,"health":health,"operations":ops.len(),"allowed":allowed,"ready":health.as_object().map(|m| !m.is_empty() && m.values().all(|v| v.as_str().unwrap_or("").starts_with("ready:"))).unwrap_or(false)})
                )?
            );
            return Ok(());
        }
        Setup { apply, yes, agent } => {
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
            let mut found = vec![];
            for (name, path, mode) in &candidates {
                found.push(json!({"agent":name,"path":path,"detected":path.exists(),"mode":mode}));
            }
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("mcp2api"));
            let proposal = json!({
                "action":"dry-run",
                "config": p,
                "mcp2api_command": [exe.to_string_lossy(), "mcp", "--config", &p.to_string_lossy()],
                "detected_agents": found,
                "notes": [
                    "No files were changed.",
                    "Auto-apply is currently implemented for OpenCode JSON only (--agent opencode --apply --yes).",
                    "For other agents, add the shown mcp2api stdio command manually.",
                    "MCP2API is local-first and secure-by-default; do not expose public endpoints without explicit auth."
                ]
            });
            if apply {
                ensure!(yes, "pass --yes to confirm config changes");
                ensure!(
                    agent == "opencode",
                    "automatic apply currently supports --agent opencode only"
                );
                let op = home.join(".config/opencode/opencode.json");
                ensure!(op.exists(), "OpenCode config not found; no changes made");
                let raw = fs::read_to_string(&op)?;
                let mut v: Value =
                    serde_json::from_str(&raw).context("OpenCode config is not valid JSON")?;
                let mcp = v
                    .as_object_mut()
                    .context("OpenCode config must be a JSON object")?
                    .entry("mcp")
                    .or_insert_with(|| json!({}));
                let mcp_obj = mcp
                    .as_object_mut()
                    .context("OpenCode mcp field must be an object")?;
                ensure!(
                    !mcp_obj.contains_key("mcp2api"),
                    "mcp2api entry already exists; no changes made"
                );
                let backup = op.with_extension("json.bak.mcp2api");
                if !backup.exists() {
                    fs::write(&backup, &raw)?;
                }
                mcp_obj.insert("mcp2api".into(), json!({"type":"local","command":[exe.to_string_lossy(),"mcp","--config",p.to_string_lossy()],"enabled":true}));
                let tmp = op.with_extension("json.tmp.mcp2api");
                fs::write(&tmp, serde_json::to_string_pretty(&v)? + "\n")?;
                fs::rename(&tmp, &op)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({"applied":true,"agent":"opencode","path":op,"backup":backup,"entry":"mcp2api","note":"backup kept; use restore command with --backup and --target --yes to revert"})
                    )?
                );
                return Ok(());
            }
            println!("{}", serde_json::to_string_pretty(&proposal)?);
            return Ok(());
        }
        Restore {
            yes,
            backup,
            target,
        } => {
            ensure!(yes, "pass --yes to confirm restore");
            let backup = backup.context("pass --backup <path>")?;
            let target = target.context("pass --target <path>")?;
            ensure!(backup.exists(), "backup not found");
            let raw = fs::read(&backup)?;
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
 ensure!(cat["operations"].as_array().unwrap().iter().any(|v|v["id"]==id&&v["revision"]==revision&&v["read"]==true),"operation unavailable or revision mismatch");
 cfg.reviewed.insert(id.clone(),cat["operations"].as_array().unwrap().iter().find(|x|x["id"]==id).unwrap()["tool"].clone());if let Some((name,_))=id.split_once('.') && let Some(bin)=cfg.servers.get(name).and_then(|s|s.command.as_ref()).filter(|_|!cfg.servers[name].trusted_local){cfg.pins.insert(name.into(),mcp2api::production::pin(bin)?);}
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
