use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    ids::{FactId, PersonId},
    library::{DomainError, Library},
    model::{ParentFact, PartnerFact, Person, Pin, RelationFact},
};

pub const EXPORT_FORMAT: &str = "relgraph.export";
pub const EXPORT_VERSION: u32 = 1;
pub const MAX_IMPORT_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_IMPORT_PEOPLE: usize = 100_000;
pub const MAX_IMPORT_FACTS: usize = 500_000;
pub const MAX_TITLE_CHARS: usize = 120;

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("无法解析或生成 JSON：{0}")]
    Json(#[from] serde_json::Error),
    #[error("这不是 RelGraph 导出文件")]
    WrongFormat,
    #[error("不支持的导出格式版本：{0}（本程序只支持版本 {EXPORT_VERSION}）")]
    UnsupportedVersion(u32),
    #[error("导出或导入的数据无效：{0}")]
    InvalidData(String),
    #[error("数据超过安全上限：{0}")]
    TooLarge(String),
}

impl From<DomainError> for ExportError {
    fn from(value: DomainError) -> Self {
        Self::InvalidData(value.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryExport {
    pub format: String,
    pub version: u32,
    pub exported_at: DateTime<Utc>,
    pub title: String,
    pub library: ExportData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportData {
    pub people: Vec<Person>,
    pub parent_facts: Vec<ParentFact>,
    pub partner_facts: Vec<PartnerFact>,
    pub relation_facts: Vec<RelationFact>,
    #[serde(default)]
    pub pins: Vec<Pin>,
}

#[derive(Debug, Clone)]
pub struct ImportedLibrary {
    pub title: String,
    pub library: Library,
}

/// Normalize a user-chosen library title. An empty title gets a stable default
/// so import and creation flows never produce a nameless library.
pub fn clean_title(title: &str) -> Result<String, ExportError> {
    let title = title.trim();
    let title = if title.is_empty() {
        "未命名资料库"
    } else {
        title
    };
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(ExportError::InvalidData(format!(
            "资料库名称不能超过 {MAX_TITLE_CHARS} 个字符"
        )));
    }
    if title.chars().any(|ch| ch.is_control()) {
        return Err(ExportError::InvalidData(
            "资料库名称不能包含换行或控制字符".to_owned(),
        ));
    }
    Ok(title.to_owned())
}

pub fn export_json(library: &Library, title: &str) -> Result<String, ExportError> {
    let title = clean_title(title)?;
    check_limits(library.people.len(), library.fact_count())?;
    let export = LibraryExport {
        format: EXPORT_FORMAT.to_owned(),
        version: EXPORT_VERSION,
        exported_at: Utc::now(),
        title,
        library: ExportData {
            people: library.people.values().cloned().collect(),
            parent_facts: library.parent_facts.values().cloned().collect(),
            partner_facts: library.partner_facts.values().cloned().collect(),
            relation_facts: library.relation_facts.values().cloned().collect(),
            pins: library.pins.values().copied().collect(),
        },
    };
    Ok(serde_json::to_string_pretty(&export)?)
}

pub fn import_json(input: &str) -> Result<ImportedLibrary, ExportError> {
    if input.len() > MAX_IMPORT_BYTES {
        return Err(ExportError::TooLarge(format!(
            "文件超过 {} MB",
            MAX_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    let export: LibraryExport = serde_json::from_str(input)?;
    if export.format != EXPORT_FORMAT {
        return Err(ExportError::WrongFormat);
    }
    if export.version != EXPORT_VERSION {
        return Err(ExportError::UnsupportedVersion(export.version));
    }
    let title = clean_title(&export.title)?;
    let data = export.library;
    check_limits(
        data.people.len(),
        data.parent_facts.len() + data.partner_facts.len() + data.relation_facts.len(),
    )?;

    let mut library = Library::empty();
    for person in data.people {
        let id = person.id;
        if library.people.insert(id, person).is_some() {
            return Err(ExportError::InvalidData(format!("人物 ID 重复：{id}")));
        }
    }
    for fact in data.parent_facts {
        let id = fact.id;
        if library.parent_facts.insert(id, fact).is_some() {
            return Err(ExportError::InvalidData(format!("亲子关系 ID 重复：{id}")));
        }
    }
    for fact in data.partner_facts {
        let id = fact.id;
        if library.partner_facts.insert(id, fact).is_some() {
            return Err(ExportError::InvalidData(format!("伴侣关系 ID 重复：{id}")));
        }
    }
    for fact in data.relation_facts {
        let id = fact.id;
        if library.relation_facts.insert(id, fact).is_some() {
            return Err(ExportError::InvalidData(format!("人际关系 ID 重复：{id}")));
        }
    }
    for pin in data.pins {
        let key = pin.key();
        if library.pins.insert(key, pin).is_some() {
            return Err(ExportError::InvalidData(
                "同一布局中出现了重复的人物位置".to_owned(),
            ));
        }
    }
    library.validate()?;
    library.revision = 0;
    Ok(ImportedLibrary { title, library })
}

fn check_limits(people: usize, facts: usize) -> Result<(), ExportError> {
    if people > MAX_IMPORT_PEOPLE {
        return Err(ExportError::TooLarge(format!("人物数量超过 {MAX_IMPORT_PEOPLE}")));
    }
    if facts > MAX_IMPORT_FACTS {
        return Err(ExportError::TooLarge(format!("关系数量超过 {MAX_IMPORT_FACTS}")));
    }
    Ok(())
}

/// Convenience for tests and migration tooling: group all fact ids by the
/// person they touch. Not used for validation.
pub fn incident_fact_ids(library: &Library, person: PersonId) -> Vec<FactId> {
    let mut ids = Vec::new();
    ids.extend(
        library
            .parent_facts
            .values()
            .filter(|f| f.parent == person || f.child == person)
            .map(|f| f.id),
    );
    ids.extend(
        library
            .partner_facts
            .values()
            .filter(|f| f.a == person || f.b == person)
            .map(|f| f.id),
    );
    ids.extend(
        library
            .relation_facts
            .values()
            .filter(|f| f.from == person || f.to == person)
            .map(|f| f.id),
    );
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        date::PartialDate,
        model::{
            Gender, LayoutKind, LifeStatus, ParentNature, PartnerNature, PartnerStatus, Period,
            RelationCategory, RelationDirection,
        },
    };

    fn sample() -> Library {
        let now = Utc::now();
        let mut library = Library::empty();
        let a = PersonId::from(uuid::Uuid::from_u128(1));
        let b = PersonId::from(uuid::Uuid::from_u128(2));
        library.people.insert(
            a,
            Person {
                id: a,
                name: "张三".into(),
                aliases: vec!["三儿".into()],
                gender: Gender::Male,
                life_status: LifeStatus::Living,
                birth_date: Some("1987-06".parse::<PartialDate>().unwrap()),
                death_date: None,
                notes: "备注".into(),
                created_at: now,
                updated_at: now,
            },
        );
        library.people.insert(
            b,
            Person {
                id: b,
                name: "李四".into(),
                aliases: vec![],
                gender: Gender::Female,
                life_status: LifeStatus::Living,
                birth_date: Some("1985".parse().unwrap()),
                death_date: None,
                notes: String::new(),
                created_at: now,
                updated_at: now,
            },
        );
        library.parent_facts.insert(
            FactId::from(uuid::Uuid::from_u128(10)),
            ParentFact {
                id: FactId::from(uuid::Uuid::from_u128(10)),
                parent: a,
                child: b,
                nature: ParentNature::Biological,
                note: String::new(),
                created_at: now,
                updated_at: now,
            },
        );
        library.partner_facts.insert(
            FactId::from(uuid::Uuid::from_u128(11)),
            PartnerFact {
                id: FactId::from(uuid::Uuid::from_u128(11)),
                a,
                b,
                nature: PartnerNature::Marriage,
                status: PartnerStatus::Ongoing,
                period: Period {
                    start: Some("2010".parse().unwrap()),
                    end: None,
                },
                note: String::new(),
                created_at: now,
                updated_at: now,
            },
        );
        library.relation_facts.insert(
            FactId::from(uuid::Uuid::from_u128(12)),
            RelationFact {
                id: FactId::from(uuid::Uuid::from_u128(12)),
                from: a,
                to: b,
                category: RelationCategory::Social,
                label: "朋友".into(),
                direction: RelationDirection::Symmetric,
                period: Period::default(),
                note: String::new(),
                created_at: now,
                updated_at: now,
            },
        );
        library.pins.insert(
            crate::model::PinKey {
                layout: LayoutKind::Family,
                person: a,
            },
            Pin {
                layout: LayoutKind::Family,
                person: a,
                x: 12.5,
                y: -3.0,
            },
        );
        // Deliberately inconsistent seed data (one pair appears as parent,
        // partner, and friend) is structurally valid for round-trip testing.
        library.validate().unwrap();
        library
    }

    #[test]
    fn export_import_round_trip_keeps_everything_but_revision() {
        let library = sample().with_revision(7);
        let json = export_json(&library, " 我的家族 ").unwrap();
        assert!(json.contains("\"format\": \"relgraph.export\""));
        let imported = import_json(&json).unwrap();
        assert_eq!(imported.title, "我的家族");
        assert_eq!(imported.library.revision, 0);
        let mut expected = library.clone();
        expected.revision = 0;
        assert_eq!(imported.library, expected);
    }

    #[test]
    fn rejects_wrong_format_version_and_invalid_structure() {
        let json = export_json(&sample(), "测试").unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value["format"] = "other".into();
        assert!(matches!(
            import_json(&value.to_string()),
            Err(ExportError::WrongFormat)
        ));

        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value["version"] = 99.into();
        assert!(matches!(
            import_json(&value.to_string()),
            Err(ExportError::UnsupportedVersion(99))
        ));

        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value["library"]["parent_facts"][0]["parent"] = "00000000-0000-0000-0000-0000000000ff".into();
        let error = import_json(&value.to_string()).unwrap_err();
        assert!(matches!(error, ExportError::InvalidData(_)));
    }

    #[test]
    fn rejects_parent_cycle_on_import() {
        let mut library = sample();
        let a = PersonId::from(uuid::Uuid::from_u128(1));
        let b = PersonId::from(uuid::Uuid::from_u128(2));
        let now = Utc::now();
        // Existing sample has a -> b; b -> a closes the loop.
        library.parent_facts.insert(
            FactId::from(uuid::Uuid::from_u128(13)),
            ParentFact {
                id: FactId::from(uuid::Uuid::from_u128(13)),
                parent: b,
                child: a,
                nature: ParentNature::Adoptive,
                note: String::new(),
                created_at: now,
                updated_at: now,
            },
        );
        assert_eq!(library.validate(), Err(DomainError::ParentCycle));
        let dto = LibraryExport {
            format: EXPORT_FORMAT.into(),
            version: EXPORT_VERSION,
            exported_at: now,
            title: "循环".into(),
            library: ExportData {
                people: library.people.values().cloned().collect(),
                parent_facts: library.parent_facts.values().cloned().collect(),
                partner_facts: library.partner_facts.values().cloned().collect(),
                relation_facts: library.relation_facts.values().cloned().collect(),
                pins: vec![],
            },
        };
        let error = import_json(&serde_json::to_string(&dto).unwrap()).unwrap_err();
        assert!(matches!(error, ExportError::InvalidData(_)));
    }

    #[test]
    fn detects_duplicate_ids_and_oversized_titles() {
        let library = sample();
        let json = export_json(&library, "测试").unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let duplicate = value["library"]["people"][0].clone();
        value["library"]["people"].as_array_mut().unwrap().push(duplicate);
        assert!(matches!(
            import_json(&value.to_string()),
            Err(ExportError::InvalidData(_))
        ));
        assert!(export_json(&library, &"长".repeat(MAX_TITLE_CHARS + 1)).is_err());
    }
}
