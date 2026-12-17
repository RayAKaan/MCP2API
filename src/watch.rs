use super::*;
use rmcp::service::NotificationContext;
use std::sync::atomic::{AtomicU64, Ordering};
#[derive(Default)]
pub struct Watch(AtomicU64);
impl Watch {
    pub fn epoch(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }
    fn changed(&self) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
}
impl rmcp::ClientHandler for Watch {
    async fn on_tool_list_changed(&self, _: NotificationContext<RoleClient>) {
        self.changed()
    }
    async fn on_prompt_list_changed(&self, _: NotificationContext<RoleClient>) {
        self.changed()
    }
    async fn on_resource_list_changed(&self, _: NotificationContext<RoleClient>) {
        self.changed()
    }
}
