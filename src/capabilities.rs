use super::*;
use rmcp::model::{GetPromptRequestParams, ReadResourceRequestParams, ToolAnnotations};
#[derive(Serialize)]
pub(crate) enum Route {
    Native,
    Resource(String),
    Prompt(String),
}
fn projected(name: String, desc: String, schema: V) -> Tool {
    Tool::new(name, desc, Arc::new(schema.as_object().unwrap().clone()))
        .with_annotations(ToolAnnotations::new().read_only(true).destructive(false))
}
pub(crate) async fn discover(c: &Client, ttl: &mut Duration) -> Result<Vec<(Tool, Route, V)>> {
    let info = c.peer_info().context("missing server capabilities")?;
    let mut all = Vec::new();
    if info.capabilities.tools.is_some() {
        let page = c.list_all_tools_with_max_pages(100).await?;
        if let Some(ms) = page.ttl_ms {
            *ttl = (*ttl).min(Duration::from_millis(ms));
        }
        for t in page.items {
            all.push((t, Route::Native, V::Null))
        }
    }
    if info.capabilities.resources.is_some() {
        let page = c.list_all_resources_with_max_pages(100).await?;
        if let Some(ms) = page.ttl_ms {
            *ttl = (*ttl).min(Duration::from_millis(ms));
        }
        for raw in page.items {
            let meta = json!(raw);
            let uri = meta["uri"]
                .as_str()
                .context("invalid resource")?
                .to_string();
            let tool = projected(
                format!("resource_{}", &digest(&uri)[..24]),
                format!("Read {} ({})", meta["name"], uri),
                json!({"type":"object","additionalProperties":false}),
            );
            all.push((tool, Route::Resource(uri), meta))
        }
    }
    if info.capabilities.prompts.is_some() {
        let page = c.list_all_prompts_with_max_pages(100).await?;
        if let Some(ms) = page.ttl_ms {
            *ttl = (*ttl).min(Duration::from_millis(ms));
        }
        for p in page.items {
            let mut props = json!({});
            let mut required = Vec::new();
            for a in p.arguments.iter().flatten() {
                props[&a.name] =
                    json!({"type":"string","description":a.description.as_deref().unwrap_or("")});
                if a.required == Some(true) {
                    required.push(&a.name)
                }
            }
            let tool = projected(
                format!("prompt_{}", p.name),
                format!(
                    "Read prompt {}. {}",
                    p.name,
                    p.description.as_deref().unwrap_or("")
                ),
                json!({"type":"object","properties":props,"required":required,"additionalProperties":false}),
            );
            all.push((tool, Route::Prompt(p.name.clone()), json!(p)))
        }
    }
    Ok(all)
}
impl Entry {
    pub(crate) async fn request(&self, c: &Call) -> Result<V> {
        match &self.route {
            Route::Native => {
                let result = self
                    .client
                    .call_tool_once(
                        CallToolRequestParams::new(self.tool.name.to_string())
                            .with_arguments(c.args.clone()),
                    )
                    .await
                    .map_err(|_| anyhow::anyhow!("transport failed"))?;
                let rmcp::model::CallToolResponse::Complete(raw) = result else {
                    bail!("interactive response not supported")
                };
                Ok(serde_json::to_value(raw)?)
            }
            Route::Resource(uri) => Ok(
                json!({"structuredContent":self.client.read_resource(ReadResourceRequestParams::new(uri)).await.map_err(|_|anyhow::anyhow!("resource read failed"))?}),
            ),
            Route::Prompt(name) => Ok(
                json!({"structuredContent":self.client.get_prompt(GetPromptRequestParams::new(name).with_arguments(c.args.clone())).await.map_err(|_|anyhow::anyhow!("prompt read failed"))?}),
            ),
        }
    }
}
