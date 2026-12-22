use serde::{Deserialize, Serialize};

/// Minimal forward-compatible contracts for future external integrations:
/// content creation workflows, multilingual states, distribution matrix, AI agents, and MCP.
/// No unused runtime servers or speculative DB tables are enabled in this version.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistributionStatus {
    PendingPublish,
    PendingLocalization,
    Published,
    Failed,
    WaitingReview,
    NotPlanned,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentLanguageVariant {
    pub locale: String, // e.g. "zh-CN", "en-US", "ja-JP"
    pub production_status: String,
    pub path_or_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformDistributionState {
    pub platform: String,
    pub locale: String,
    pub status: DistributionStatus,
    pub external_url: Option<String>,
    pub last_updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentTopicContract {
    pub topic_id: String,
    pub title: String,
    /// e.g. ["article", "video", "image"]
    pub asset_types: Vec<String>,
    pub variants: Vec<ContentLanguageVariant>,
    pub distributions: Vec<PlatformDistributionState>,
    /// Linked LittleTick task or goal ID if human action is required.
    pub linked_task_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalActionEnvelope {
    pub schema_version: u32,
    pub source_tool: String, // e.g. "content-publisher" | "video-pipeline" | "local-agent" | "codex"
    pub action: String,      // e.g. "sync_ai_task" | "request_human_review" | "create_inbox"
    pub idempotency_key: String,
    pub payload: serde_json::Value,
}
