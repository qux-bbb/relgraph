use std::path::Path;

use relgraph_core::{DomainError, ExportError};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{0}")]
    Domain(#[from] DomainError),
    #[error("{0}")]
    Export(#[from] ExportError),
    #[error("这里不是 RelGraph 资料库：{0}")]
    NotALibrary(String),
    #[error("目标资料库目录已经存在：{0}")]
    AlreadyExists(String),
    #[error("资料库格式版本为 {found}，当前程序只支持到版本 {supported}；请升级 RelGraph 后再打开")]
    UnsupportedSchema { found: u32, supported: u32 },
    #[error("资料库格式版本为 {found}，需要先迁移到版本 {supported}；请保留原文件并使用相应的迁移工具")]
    MigrationRequired { found: u32, supported: u32 },
    #[error("资料库数据损坏或与清单不一致：{0}")]
    Corrupt(String),
    #[error("资料库保存的内容与预期不一致，已回滚")]
    RevisionConflict,
    #[error("数据库操作失败：{0}")]
    Database(String),
    #[error("文件读写失败：{0}")]
    Io(String),
    #[error("导入文件无效：{0}")]
    Validation(String),
}

pub fn io_error(path: &Path, source: std::io::Error) -> StoreError {
    StoreError::Io(format!("{}：{source}", path.display()))
}
