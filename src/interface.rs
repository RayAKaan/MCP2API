use super::*;
use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Path as Route, State},
    http::{Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use rmcp::{
    RoleServer, ServerHandler,
    model::{
        CallToolResponse, CallToolResult, ContentBlock, ListToolsResult, PaginatedRequestParams,
        ServerCapabilities, ServerConfig,
    },
    service::RequestContext,
};
use subtle::ConstantTimeEq;

fn words(s: &str) -> std::collections::BTreeSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let x = w.to_lowercase();
            let root = x
                .strip_suffix("s")
                .filter(|_| x.len() > 3 && !x.ends_with("ss"))
                .unwrap_or(&x);
            match root {
                "lookup" | "get" | "retrieve" | "fetch" | "read" => "lookup",
                "ticket" | "bug" | "issue" => "issue",
                "discussion" | "chat" | "conversation" | "message" => "message",
                "document" | "file" => "file",
                "user" | "person" | "account" => "user",
                "combine" | "join" | "correlate" | "match" => "join",
                "rank" | "highest" | "top" => "top",
                "5" | "five" => "five",
                _ => root,
            }
            .to_string()
        })
        .collect()
}
pub fn search(list: &V, q: &str) -> V {
    let tokens = words(q);
    let mut hits = Vec::new();
    for op in list["operations"].as_array().unwrap() {
        let id = op["id"].as_str().unwrap();
        let text = op["tool"]["description"].as_str().unwrap_or("");
        let score = if id == q {
            usize::MAX
        } else {
            {
                let names = words(id);
                let desc = words(text);
                let fields = words(
                    &op["tool"]["inputSchema"]["properties"]
                        .as_object()
                        .map(|o| o.keys().cloned().collect::<Vec<_>>().join(" "))
                        .unwrap_or_default(),
                );
                let hits = names.intersection(&tokens).count();
                (hits * 6
                    + desc.intersection(&tokens).count() * 2
                    + fields.intersection(&tokens).count())
                    * 100
                    / (names.len() + 1)
            }
        };
        if score > 0 || q.is_empty() {
            hits.push((
                score,
                json!({"id":id,"description":text.chars().take(150).collect::<String>()}),
            ))
        }
    }
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    let mut out = json!({"matches":hits.len(),"candidates":hits.into_iter().take(8).map(|h|h.1).collect::<Vec<_>>()});
    if out["matches"] == 0 {
        out["hint"] = json!(
            if list["operations"].as_array().is_none_or(|a| a.is_empty()) {
                "no approved tools are visible yet; review with 'mcp2api list' and grant tools with 'mcp2api grant <id> <revision>'"
            } else {
                "no approved tool matched; try an exact tool id or a word from its description"
            }
        );
    }
    out
}
fn slug(id: &str) -> String {
    id.bytes().map(|c| format!("{c:02x}")).collect()
}
pub fn openapi(list: &V) -> V {
    let mut paths = serde_json::Map::new();
    for item in list["operations"].as_array().unwrap() {
        let id = item["id"].as_str().unwrap();
        let key = slug(id);
        let t = &item["tool"];
        // Give embedded schemas their own document base for local JSON Pointers.
        let mut schema = t["inputSchema"].clone();
        if let Some(obj) = schema.as_object_mut() {
            obj.entry("$id")
                .or_insert_with(|| json!(format!("urn:mcp2api:{key}")));
        }
        paths.insert(format!("/v1/tools/{key}"),json!({"post":{"operationId":format!("call_{key}"),"summary":id,"description":t["description"].as_str().unwrap_or(""),"x-revision":item["revision"],"requestBody":{"required":true,"content":{"application/json":{"schema":schema}}},"responses":{"200":{"description":"MCP result and receipt"},"422":{"description":"Denied, invalid or failed"}}}}));
    }
    json!({"openapi":"3.1.0","info":{"title":"MCP2API","version":env!("CARGO_PKG_VERSION")},"components":{"securitySchemes":{"bearer":{"type":"http","scheme":"bearer"}}},"security":[{"bearer":[]}],"paths":paths})
}
pub async fn invoke(e: &Engine, name: &str, mut args: V) -> Result<V> {
    let mode = if name == "run" {
        args.as_object_mut()
            .and_then(|x| x.remove("mode"))
            .map(serde_json::from_value::<String>)
            .transpose()?
            .unwrap_or_else(|| "execute".into())
    } else {
        "execute".into()
    };
    if name == "run" && mode == "evidence" {
        return e
            .receipt(args["execution"].as_str().context("receipt ID required")?)
            .await;
    }
    if name == "run" && !matches!(mode.as_str(), "preview" | "execute") {
        if mode == "slice" {
            let i = args
                .get("cursor")
                .map(|v| serde_json::from_value::<usize>(v.clone()))
                .transpose()?
                .unwrap_or(0);
            let size = args
                .get("size")
                .map(|v| serde_json::from_value::<usize>(v.clone()))
                .transpose()?
                .unwrap_or(32);
            ensure!((1..=128).contains(&size), "invalid size");
            let out = e
                .job("result", json!({"execution":args["execution"]}))
                .await?;
            let rows = out["result"]["rows"]
                .as_array()
                .context("tabular result required")?;
            ensure!(i <= rows.len(), "cursor out of range");
            let end = (i + size).min(rows.len());
            return Ok(
                json!({"execution":args["execution"],"rows":rows[i..end],"next":(end<rows.len()).then_some(end),"remaining":rows.len()-end,"stored_rows":rows.len(),"source_truncated":out["result"]["truncated"]}),
            );
        }
        return e.job(&mode, args).await;
    }
    let compact = if matches!(name, "call" | "run") {
        args.as_object_mut()
            .and_then(|o| o.remove("compact"))
            .map(serde_json::from_value::<bool>)
            .transpose()?
            .unwrap_or(false)
    } else {
        false
    };
    match name {
        "search" => Ok(search(
            &e.catalog(false).await?,
            args["query"].as_str().context("query required")?,
        )),
        "inspect" => {
            let id = args["id"].as_str().context("id required")?;
            match id {
                "@run" | "@call" => Ok(contract::schema(&id[1..])),
                _ => e.inspect(id).await,
            }
        }
        "call" | "run" | "preview" => {
            let p: Plan = if name == "call" {
                Plan {
                    calls: vec![serde_json::from_value(args)?],
                    pages: None,
                    serial: false,
                    join: None,
                    combine: None,
                    group: None,
                }
            } else {
                serde_json::from_value(args)?
            };
            if name == "preview" || mode == "preview" {
                return e.preview(&p).await;
            }
            if compact {
                e.execute_compact(p).await
            } else {
                e.execute(p).await
            }
        }
        _ => bail!("unknown action"),
    }
}
fn reply(result: Result<V>) -> Response {
    match result {
        Ok(v) => Json(v).into_response(),
        Err(err) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error":err.to_string()})),
        )
            .into_response(),
    }
}
async fn auth(
    State((key, host, svc)): State<(String, String, Arc<production::Service>)>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let h = req.headers();
    let token = h
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if h.contains_key("origin")
        || h.get("host").and_then(|s| s.to_str().ok()) != Some(host.as_str())
        || !bool::from(key.as_bytes().ct_eq(token.as_bytes()))
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    use std::sync::atomic::Ordering::Relaxed;
    let Ok(_permit) = svc.admission.try_acquire() else {
        svc.rejected.fetch_add(1, Relaxed);
        return (StatusCode::SERVICE_UNAVAILABLE, [("retry-after", "1")]).into_response();
    };
    svc.accepted.fetch_add(1, Relaxed);
    let mut res = match timeout(Duration::from_secs(90), next.run(req)).await {
        Ok(response) => response,
        Err(_) => StatusCode::GATEWAY_TIMEOUT.into_response(),
    };
    if !res.status().is_success() {
        svc.errors.fetch_add(1, Relaxed);
    }
    res.headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    res
}
async fn generated(
    State(e): State<Engine>,
    Route(key): Route<String>,
    Json(args): Json<serde_json::Map<String, V>>,
) -> Response {
    reply(
        async {
            let list = e.catalog(false).await?;
            let item = list["operations"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| slug(x["id"].as_str().unwrap()) == key)
                .context("unknown route")?;
            invoke(
                &e,
                "call",
                json!({"id":item["id"],"revision":item["revision"],"args":args}),
            )
            .await
        }
        .await,
    )
}
pub async fn http(e: Engine, port: u16, key: String) -> Result<()> {
    ensure!(
        key.len() >= 32 && key.bytes().all(|b| b.is_ascii_graphic()),
        "MCP2API_TOKEN must contain at least 32 visible ASCII characters"
    );
    let socket = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let addr = socket.local_addr()?.to_string();
    let app=Router::new()
 .route("/health/live",get(||async{StatusCode::OK}))
 .route("/health/ready",get(|State(e):State<Engine>|async move{if e.ready().await{StatusCode::OK}else{StatusCode::SERVICE_UNAVAILABLE}}))
 .route("/metrics",get(|State(e):State<Engine>|async move{Json(e.service.metrics())}))
 .route("/openapi.json",get(|State(e):State<Engine>|async move{reply(e.catalog(false).await.map(|v|openapi(&v)))}))
 .route("/v1/receipts/{id}",get(|State(e):State<Engine>,Route(id):Route<String>|async move{reply(e.receipt(&id).await)}))
 .route("/v1/tools",get(|State(e):State<Engine>|async move{reply(e.catalog(false).await)}))
 .route("/v1/tools/{key}",post(generated))
 .route("/v1/{action}",post(|State(e):State<Engine>,Route(action):Route<String>,Json(args):Json<V>|async move{reply(invoke(&e,&action,args).await)}))
 .layer(DefaultBodyLimit::max(1024*1024))
 .layer(middleware::from_fn_with_state((format!("Bearer {key}"),addr.clone(),e.service.clone()),auth))
 .with_state(e);
    eprintln!(
        "MCP2API {} listening on http://{addr}",
        env!("CARGO_PKG_VERSION")
    );
    eprintln!("health:  /health/ready  /health/live");
    eprintln!("api:     /v1/search /v1/inspect /v1/call /v1/run /v1/tools");
    axum::serve(socket, app)
        .with_graceful_shutdown(production::shutdown())
        .await?;
    Ok(())
}
impl ServerHandler for Engine {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, rmcp::ErrorData> {
        let tools = if std::env::var("MCP2API_FULL_MENU").as_deref() != Ok("1") {
            [("search","Find approved tool IDs by action or field. Returns id and description; inspect before use."),("inspect","Show the input schema, approval state and revision for a tool ID (or @call/@run)."),("call","Invoke an approved tool by ID. Optional view projects the result locally (filter, sort, limit, fields, distinct, aggregate) before it is returned."),("run","Preview or execute one or more reads. Bind a later argument to an earlier result with [index, JSON pointer]. Use mode for execution checkpoints (status, part, result, cancel, resume).")].into_iter().map(|(n,d)|{
 let schema=match n{
 "run"=>json!({"type":"object","properties":{"calls":{"type":"array","items":{"type":"object"}},"mode":{"type":"string"}}}),
 "call"=>json!({"type":"object","properties":{"id":{"type":"string"},"args":{"type":"object"},"view":{"type":"object"}},"required":["id"]}),
 _=>contract::schema(n)};
 Tool::new(n,d,Arc::new(schema.as_object().unwrap().clone()))
 }).collect()
        } else {
            [("search","Find approved IDs by action or field. Inspect before use."),("inspect","Read schema and approved revision."),("call","Call a reviewed read. Set compact for a receipt ID."),("run","Preview or execute reads. Bind argument to [earlier index, JSON pointer]. Use start for local checkpoints and status, part, result, cancel or resume with execution ID. Evidence uses receipt ID.")].into_iter().map(|(n,d)|Tool::new(n,d,Arc::new(contract::schema(n).as_object().unwrap().clone()))).collect()
        };
        Ok(ListToolsResult {
            tools,
            ..Default::default()
        })
    }
    async fn call_tool(
        &self,
        r: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, rmcp::ErrorData> {
        let mut a = r.arguments.unwrap_or_default();
        if r.name == "call" || (r.name == "run" && a.get("mode").is_none_or(|v| v == "execute")) {
            a.entry("compact").or_insert(json!(true));
        }
        let ans = invoke(self, &r.name, V::Object(a)).await;
        Ok(match ans {
            Ok(v) => CallToolResult::success(vec![ContentBlock::text(v.to_string())]),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(e.to_string())]),
        }
        .into())
    }
}
