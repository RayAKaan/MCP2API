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
