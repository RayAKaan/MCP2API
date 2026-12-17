//! Offline demonstration. The server runs in a separate subprocess over real MCP stdio.
use anyhow::Result;
use mcp2api::{Config, Engine, Server, save};
use rmcp::{RoleServer, ServerHandler, ServiceExt, model::*, service::RequestContext};
use serde_json::json;
use std::sync::Arc;
pub struct Sample;
impl ServerHandler for Sample {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, rmcp::ErrorData> {
        Ok(ListToolsResult {
            tools: vec![
                Tool::new(
                    "scores",
                    "List 10,000 sample scores",
                    Arc::new(
                        json!({"type":"object","additionalProperties":false})
                            .as_object()
                            .unwrap()
                            .clone(),
                    ),
                )
                .with_annotations(ToolAnnotations::new().read_only(true)),
            ],
            ..Default::default()
        })
    }
    async fn call_tool(
        &self,
        r: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, rmcp::ErrorData> {
        if r.name != "scores" {
            return Ok(CallToolResult::error(vec![ContentBlock::text("unknown operation")]).into());
        }
        let rows: Vec<_> = (0..10000).map(|i| json!({"id":i,"score":i%100})).collect();
        Ok(CallToolResult::success(vec![ContentBlock::text(
            serde_json::to_string(&rows).unwrap(),
        )])
        .into())
    }
}
pub async fn server() -> Result<()> {
    Sample
        .serve(rmcp::transport::stdio())
        .await?
        .waiting()
        .await?;
    Ok(())
}
pub async fn demo() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let p = dir.path().join("demo.json");
    let mut c = Config::default();
    c.servers.insert(
        "local".into(),
        Server {
            command: Some(std::env::current_exe()?.to_string_lossy().into_owned()),
            args: vec!["sample-server".into()],
            trusted_local: true,
            ..Default::default()
        },
    );
    save(&p, &c)?;
    let e = Engine::open(p.clone()).await?;
    let entry = e.catalog(true).await?["operations"][0].clone();
    c.grants.insert(
        "local.scores".into(),
        entry["revision"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("sample server unavailable"))?
            .into(),
    );
    save(&p, &c)?;
    let out=e.execute(serde_json::from_value(json!({"calls":[{"id":"local.scores","view":{"expect":10000,"unique":"id","sort":"score","descending":true,"limit":5}}]}))?).await?;
    let expected: Vec<_> = (0..5).map(|i| json!({"id":99+i*100,"score":99})).collect();
    anyhow::ensure!(out["result"]["rows"] == json!(expected), "sample mismatch");
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
