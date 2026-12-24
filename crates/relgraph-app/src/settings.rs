use std::{
    env, fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

pub const RECENT_LIMIT: usize = 8;
pub const LIBRARY_EXTENSION: &str = "relgraph";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecentLibrary {
    pub path: PathBuf,
    pub title: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppSettings {
    #[serde(default)]
    pub recent: Vec<RecentLibrary>,
}

impl AppSettings {
    pub fn remember(&mut self, path: &Path, title: &str) {
        let key = path_key(path);
        self.recent.retain(|entry| path_key(&entry.path) != key);
        self.recent.insert(
            0,
            RecentLibrary {
                path: path.to_path_buf(),
                title: title.to_owned(),
            },
        );
        self.recent.truncate(RECENT_LIMIT);
    }

    #[cfg(test)]
    pub fn forget(&mut self, path: &Path) {
        let key = path_key(path);
        self.recent.retain(|entry| path_key(&entry.path) != key);
    }
}

pub fn config_dir() -> PathBuf {
    match env::var_os("LOCALAPPDATA") {
        Some(base) if !base.is_empty() => PathBuf::from(base).join("RelGraph"),
        _ => env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(".relgraph"),
    }
}

pub fn settings_file() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn default_library_root() -> PathBuf {
    match env::var_os("USERPROFILE") {
        Some(base) if !base.is_empty() => PathBuf::from(base).join("Documents").join("RelGraph"),
        _ => env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("RelGraph"),
    }
}

pub fn load_settings() -> AppSettings {
    load_settings_from(&settings_file()).unwrap_or_default()
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    save_settings_to(&settings_file(), settings)
}

pub fn load_settings_from(path: &Path) -> Result<AppSettings, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(AppSettings::default()),
        Err(err) => return Err(format!("无法读取设置：{err}")),
    };
    let mut settings: AppSettings =
        serde_json::from_str(&text).map_err(|err| format!("设置文件格式无效：{err}"))?;
    settings.recent.retain(|entry| entry.path.exists());
    settings.recent.truncate(RECENT_LIMIT);
    Ok(settings)
}

pub fn save_settings_to(path: &Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|err| format!("无法创建设置目录：{err}"))?;
    }
    let json = serde_json::to_string_pretty(settings).map_err(|err| format!("无法序列化设置：{err}"))?;
    let temp = path.with_extension(format!("json.{}.tmp", uuid::Uuid::now_v7()));
    fs::write(&temp, json).map_err(|err| format!("无法写入设置：{err}"))?;
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("无法保存设置：{err}"));
    }
    Ok(())
}

/// Turn a library title into a portable Windows directory name. The worker
/// still creates the directory exclusively, so this function never touches
/// the filesystem.
pub fn sanitize_file_stem(title: &str) -> String {
    let mut cleaned: String = title
        .chars()
        .map(|ch| {
            if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || ch.is_control() {
                '_'
            } else {
                ch
            }
        })
        .collect();
    cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_owned();
    if cleaned.chars().count() > 60 {
        cleaned = cleaned.chars().take(60).collect::<String>().trim_end().to_owned();
    }
    if cleaned.is_empty() || cleaned.chars().all(|ch| ch == '_' || ch == '.') {
        "我的家族".to_owned()
    } else {
        cleaned
    }
}

pub fn library_path_for(root: &Path, title: &str) -> PathBuf {
    root.join(format!("{}.{LIBRARY_EXTENSION}", sanitize_file_stem(title)))
}

/// Return `root/title.relgraph`, adding " (2)", " (3)"… only when the path is
/// already taken. Used for imports, where the user has already chosen a file
/// to import and a name collision should not block the flow.
pub fn unique_library_path(root: &Path, title: &str) -> PathBuf {
    let stem = sanitize_file_stem(title);
    let first = root.join(format!("{stem}.{LIBRARY_EXTENSION}"));
    if !first.exists() {
        return first;
    }
    for index in 2..10_000 {
        let candidate = root.join(format!("{stem} ({index}).{LIBRARY_EXTENSION}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    root.join(format!("{stem} ({}).{LIBRARY_EXTENSION}", uuid::Uuid::now_v7()))
}

fn path_key(path: &Path) -> String {
    fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn file_stem_replaces_windows_reserved_characters() {
        assert_eq!(sanitize_file_stem(" 我的:家族/关系? "), "我的_家族_关系_");
        assert_eq!(sanitize_file_stem("家族... "), "家族");
        assert_eq!(sanitize_file_stem("..."), "我的家族");
        assert_eq!(sanitize_file_stem(""), "我的家族");
        assert_eq!(sanitize_file_stem("A".repeat(80).as_str()).chars().count(), 60);
        assert_eq!(
            library_path_for(Path::new("C:/r"), "我的家族"),
            PathBuf::from("C:/r/我的家族.relgraph")
        );
    }

    #[test]
    fn unique_paths_only_add_suffix_on_collision() {
        let temp = TempDir::new().unwrap();
        let first = unique_library_path(temp.path(), "测试");
        assert_eq!(first.file_name().unwrap(), "测试.relgraph");
        std::fs::create_dir(&first).unwrap();
        let second = unique_library_path(temp.path(), "测试");
        assert_eq!(second.file_name().unwrap(), "测试 (2).relgraph");
        std::fs::create_dir(&second).unwrap();
        assert_eq!(
            unique_library_path(temp.path(), "测试").file_name().unwrap(),
            "测试 (3).relgraph"
        );
    }

    #[test]
    fn remember_deduplicates_and_reorders() {
        let mut settings = AppSettings::default();
        for index in 0..12 {
            settings.remember(
                Path::new(&format!("C:/data/library-{index}.relgraph")),
                &format!("库 {index}"),
            );
        }
        assert_eq!(settings.recent.len(), RECENT_LIMIT);
        assert_eq!(settings.recent[0].title, "库 11");
        // library-8 was already evicted by the 8-item limit above; library-10 is
        // still present and must be moved to the front, not duplicated.
        settings.remember(Path::new("C:/DATA/library-10.relgraph"), "新标题");
        assert_eq!(settings.recent.len(), RECENT_LIMIT);
        assert_eq!(settings.recent[0].title, "新标题");
        assert_eq!(
            settings
                .recent
                .iter()
                .filter(|entry| entry.path.ends_with("library-10.relgraph"))
                .count(),
            1
        );
        assert_eq!(
            settings
                .recent
                .iter()
                .filter(|entry| entry.title == "新标题")
                .count(),
            1
        );
        settings.forget(Path::new("C:/data/library-10.relgraph"));
        assert!(settings.recent.iter().all(|entry| entry.title != "新标题"));
    }

    #[test]
    fn settings_round_trip_and_missing_file_are_safe() {
        let temp = TempDir::new().unwrap();
        let file = temp.path().join("settings.json");
        assert_eq!(load_settings_from(&file).unwrap(), AppSettings::default());

        let dir_a = temp.path().join("A.relgraph");
        let dir_b = temp.path().join("B.relgraph");
        std::fs::create_dir(&dir_a).unwrap();
        std::fs::create_dir(&dir_b).unwrap();
        let mut settings = AppSettings::default();
        settings.remember(&dir_a, "甲");
        settings.remember(&dir_b, "乙");
        save_settings_to(&file, &settings).unwrap();
        let loaded = load_settings_from(&file).unwrap();
        assert_eq!(loaded.recent.len(), 2);
        assert_eq!(loaded.recent[0].title, "乙");

        std::fs::remove_dir(&dir_a).unwrap();
        let loaded = load_settings_from(&file).unwrap();
        assert_eq!(loaded.recent.len(), 1);
        assert_eq!(loaded.recent[0].title, "乙");
    }
}
