use thiserror::Error;

#[derive(Debug, Error)]
pub enum LittleTickError {
    #[error("数据库错误: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("序列化错误: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("未找到目标记录: {0}")]
    NotFound(String),

    #[error("参数无效: {0}")]
    InvalidInput(String),

    #[error("状态冲突: {0}")]
    Conflict(String),

    #[error("数据库完整性异常，已隔离到 {quarantined_path}: {reason}")]
    CorruptDatabase {
        quarantined_path: String,
        reason: String,
    },
}

pub type Result<T> = std::result::Result<T, LittleTickError>;
