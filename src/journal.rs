use super::*;
type Write = (
    String,
    tokio::sync::oneshot::Sender<std::result::Result<usize, String>>,
);
#[derive(Clone)]
pub struct Journal(std::sync::mpsc::SyncSender<Write>);
impl Journal {
    pub fn new(path: PathBuf) -> Result<Self> {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Write>(256);
        let group = std::env::var("MCP2API_JOURNAL").unwrap_or_default() == "group";
        std::thread::Builder::new()
            .name("journal".into())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    let mut batch = vec![first];
                    if group {
                        while batch.len() < 32 {
                            match rx.recv_timeout(Duration::from_micros(100)) {
                                Ok(item) => batch.push(item),
                                Err(_) => break,
                            }
                        }
                    }
                    let mut data = String::new();
                    for (row, _) in &batch {
                        data.push_str(row);
                        data.push('\n')
                    }
                    let result = audit::append(&path, &data)
                        .map(|_| batch.len())
                        .map_err(|e| e.to_string());
                    for (_, sender) in batch {
                        let _ = sender.send(result.clone());
                    }
                }
            })?;
        Ok(Self(tx))
    }
    pub async fn write(&self, v: &V) -> Result<usize> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.0
            .try_send((serde_json::to_string(v)?, tx))
            .map_err(|_| anyhow::anyhow!("journal busy"))?;
        rx.await?.map_err(anyhow::Error::msg)
    }
}
