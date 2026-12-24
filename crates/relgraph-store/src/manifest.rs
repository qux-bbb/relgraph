use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{StoreError, error::io_error};

pub const LIBRARY_FORMAT: &str = "relgraph.library";
pub const SCHEMA_VERSION: u32 = 1;
pub const MANIFEST_FILE: &str = "manifest.json";
pub const DATA_DIR: &str = "surreal";
pub const LIBRARY_DIR_EXTENSION: &str = "relgraph";
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub schema_version: u32,
    pub library_id: Uuid,
    pub title: String,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
}

impl Manifest {
    pub fn new(title: String) -> Self {
        let now = Utc::now();
        Self {
            format: LIBRARY_FORMAT.to_owned(),
            schema_version: SCHEMA_VERSION,
            library_id: Uuid::now_v7(),
            title,
            created_at: now,
            updated_at: Some(now),
        }
    }

    pub fn to_json(&self) -> Result<String, StoreError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| StoreError::Corrupt(format!("无法生成资料库清单：{err}")))
    }
}

pub fn manifest_path(library_dir: &Path) -> PathBuf {
    library_dir.join(MANIFEST_FILE)
}

pub fn data_dir(library_dir: &Path) -> PathBuf {
    library_dir.join(DATA_DIR)
}

/// Read and validate the manifest without applying migrations.
///
/// A directory that does not contain a RelGraph manifest is never silently
/// initialized as a library. Version checks happen before the database is
/// opened so a newer format cannot be modified by an older application.
pub fn read_manifest(library_dir: &Path) -> Result<Manifest, StoreError> {
    let path = manifest_path(library_dir);
    let metadata = fs::metadata(&path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            StoreError::NotALibrary(format!("目录中没有 {MANIFEST_FILE}：{}", library_dir.display()))
        } else {
            io_error(&path, err)
        }
    })?;
    if metadata.len() > MAX_MANIFEST_BYTES {
        return Err(StoreError::Corrupt("资料库清单异常地大".to_owned()));
    }
    let text = fs::read_to_string(&path).map_err(|err| io_error(&path, err))?;
    let manifest: Manifest = serde_json::from_str(&text)
        .map_err(|err| StoreError::Corrupt(format!("资料库清单无法解析：{err}")))?;
    if manifest.format != LIBRARY_FORMAT {
        return Err(StoreError::NotALibrary(
            "manifest.json 不是 RelGraph 资料库清单".to_owned(),
        ));
    }
    if manifest.title.trim().is_empty() || manifest.title.chars().count() > 120 {
        return Err(StoreError::Corrupt("资料库名称无效".to_owned()));
    }
    if manifest.schema_version > SCHEMA_VERSION {
        return Err(StoreError::UnsupportedSchema {
            found: manifest.schema_version,
            supported: SCHEMA_VERSION,
        });
    }
    if manifest.schema_version < SCHEMA_VERSION {
        return Err(StoreError::MigrationRequired {
            found: manifest.schema_version,
            supported: SCHEMA_VERSION,
        });
    }
    if !data_dir(library_dir).is_dir() {
        return Err(StoreError::Corrupt("资料库缺少 surreal 数据目录".to_owned()));
    }
    Ok(manifest)
}

/// Write a small JSON/text file atomically through a sibling temporary file.
/// Used for canonical exports and for manifest edits. The temp file lives in
/// the same directory so the final rename stays on one volume.
pub fn write_text_atomic(target: &Path, text: &str) -> Result<(), StoreError> {
    let parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|err| io_error(parent, err))?;
    let file_name = target
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| StoreError::Io("目标文件名无效".to_owned()))?;
    let temp = parent.join(format!(".{file_name}.{}.tmp", Uuid::now_v7()));
    let result = (|| -> Result<(), StoreError> {
        let mut file = fs::File::create(&temp).map_err(|err| io_error(&temp, err))?;
        file.write_all(text.as_bytes())
            .map_err(|err| io_error(&temp, err))?;
        file.sync_all().map_err(|err| io_error(&temp, err))?;
        drop(file);
        fs::rename(&temp, target).map_err(|err| io_error(target, err))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub fn backup_file_name(title: &str) -> String {
    let safe: String = title
        .chars()
        .map(|ch| {
            if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || ch.is_control() {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let safe = safe.trim().trim_matches('.').trim();
    let stem = if safe.is_empty() { "RelGraph" } else { safe };
    format!("{stem}.relgraph.json")
}

pub fn timestamped_backup_name(title: &str) -> String {
    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    backup_file_name(title).replace(".relgraph.json", &format!("-{stamp}.relgraph.json"))
}

/// Remove staging directories older than a day. Failure is ignored: cleanup is
/// opportunistic and never allowed to block opening a valid library.
pub fn cleanup_stale_staging(parent: &Path) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(24 * 60 * 60);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with(".relgraph-staging-") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.modified().is_ok_and(|modified| modified < cutoff) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}
