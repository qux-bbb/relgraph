use std::{fmt, str::FromStr};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    date::PartialDate,
    ids::{FactId, PersonId},
};

macro_rules! label_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $key:literal, $label:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {$(
                    Self::$variant => $key,
                )+}
            }

            pub const fn label_zh(self) -> &'static str {
                match self {$(
                    Self::$variant => $label,
                )+}
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.label_zh())
            }
        }

        impl FromStr for $name {
            type Err = String;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {$(
                    $key => Ok(Self::$variant),
                )+
                    other => Err(format!("未知的 {} 取值：{other}", stringify!($name))),
                }
            }
        }
    };
}

label_enum!(
    Gender {
        Unknown => "unknown", "未知",
        Female => "female", "女",
        Male => "male", "男",
        Other => "other", "其他",
    }
);

label_enum!(
    LifeStatus {
        Unknown => "unknown", "未知",
        Living => "living", "在世",
        Deceased => "deceased", "已故",
    }
);

label_enum!(
    ParentNature {
        Biological => "biological", "生物",
        Adoptive => "adoptive", "收养",
        Step => "step", "继亲",
        Foster => "foster", "寄养",
        Guardian => "guardian", "监护",
    }
);

label_enum!(
    PartnerNature {
        Marriage => "marriage", "婚姻",
        Partnership => "partnership", "伴侣",
        Engagement => "engagement", "订婚",
    }
);

label_enum!(
    PartnerStatus {
        Ongoing => "ongoing", "持续",
        Ended => "ended", "已结束",
        Unknown => "unknown", "未知",
    }
);

label_enum!(
    RelationCategory {
        Family => "family", "亲属",
        Social => "social", "社交",
        Work => "work", "工作",
        Other => "other", "其他",
    }
);

label_enum!(
    RelationDirection {
        Directed => "directed", "有向",
        Symmetric => "symmetric", "无向",
    }
);

label_enum!(
    LayoutKind {
        Family => "family", "家族层级",
        Force => "force", "自由关系",
    }
);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Period {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<PartialDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<PartialDate>,
}

impl Period {
    pub fn new(start: Option<PartialDate>, end: Option<PartialDate>) -> Self {
        Self { start, end }
    }

    pub fn validate(&self) -> Result<(), String> {
        if let (Some(start), Some(end)) = (self.start, self.end)
            && start.earliest() > end.latest()
        {
            return Err("结束日期不能早于开始日期".to_owned());
        }
        Ok(())
    }
}

pub const MAX_NAME_CHARS: usize = 80;
pub const MAX_ALIAS_CHARS: usize = 80;
pub const MAX_ALIASES: usize = 32;
pub const MAX_LABEL_CHARS: usize = 80;
pub const MAX_NOTE_CHARS: usize = 20_000;

fn check_single_line(field: &str, value: &str, max_chars: usize) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{field}不能为空"));
    }
    if value.chars().count() > max_chars {
        return Err(format!("{field}不能超过 {max_chars} 个字符"));
    }
    if value.chars().any(|ch| ch.is_control()) {
        return Err(format!("{field}不能包含换行或控制字符"));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: PersonId,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub gender: Gender,
    pub life_status: LifeStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth_date: Option<PartialDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub death_date: Option<PartialDate>,
    #[serde(default)]
    pub notes: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Person {
    pub fn validate(&self) -> Result<(), String> {
        check_single_line("姓名", &self.name, MAX_NAME_CHARS)?;
        if self.aliases.len() > MAX_ALIASES {
            return Err(format!("别名不能超过 {MAX_ALIASES} 个"));
        }
        for alias in &self.aliases {
            check_single_line("别名", alias, MAX_ALIAS_CHARS)?;
        }
        if self.notes.chars().count() > MAX_NOTE_CHARS {
            return Err(format!("备注不能超过 {MAX_NOTE_CHARS} 个字符"));
        }
        if self.life_status == LifeStatus::Living && self.death_date.is_some() {
            return Err("在世人物不能填写去世日期".to_owned());
        }
        if let (Some(birth), Some(death)) = (self.birth_date, self.death_date)
            && birth.earliest() > death.latest()
        {
            return Err("去世日期不能早于出生日期".to_owned());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParentFact {
    pub id: FactId,
    pub parent: PersonId,
    pub child: PersonId,
    pub nature: ParentNature,
    #[serde(default)]
    pub note: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl ParentFact {
    pub fn dedupe_key(&self) -> String {
        key_parts(&[
            "parent",
            &self.parent.to_string(),
            &self.child.to_string(),
            self.nature.as_str(),
        ])
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.parent == self.child {
            return Err("一个人不能是自己的父母".to_owned());
        }
        if self.note.chars().count() > MAX_NOTE_CHARS {
            return Err(format!("备注不能超过 {MAX_NOTE_CHARS} 个字符"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerFact {
    pub id: FactId,
    pub a: PersonId,
    pub b: PersonId,
    pub nature: PartnerNature,
    pub status: PartnerStatus,
    #[serde(default)]
    pub period: Period,
    #[serde(default)]
    pub note: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl PartnerFact {
    pub fn dedupe_key(&self) -> String {
        key_parts(&[
            "partner",
            &self.a.to_string(),
            &self.b.to_string(),
            self.nature.as_str(),
            self.status.as_str(),
            &date_key(self.period.start),
            &date_key(self.period.end),
        ])
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.a == self.b {
            return Err("一个人不能是自己的伴侣".to_owned());
        }
        if self.a > self.b {
            return Err("伴侣关系的两端没有按固定顺序保存".to_owned());
        }
        self.period.validate()?;
        if self.status == PartnerStatus::Ongoing && self.period.end.is_some() {
            return Err("已填写结束日期时，伴侣状态不能是“持续”".to_owned());
        }
        if self.note.chars().count() > MAX_NOTE_CHARS {
            return Err(format!("备注不能超过 {MAX_NOTE_CHARS} 个字符"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationFact {
    pub id: FactId,
    pub from: PersonId,
    pub to: PersonId,
    pub category: RelationCategory,
    pub label: String,
    pub direction: RelationDirection,
    #[serde(default)]
    pub period: Period,
    #[serde(default)]
    pub note: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl RelationFact {
    pub fn dedupe_key(&self) -> String {
        key_parts(&[
            "relation",
            &self.from.to_string(),
            &self.to.to_string(),
            self.category.as_str(),
            &self.label,
            self.direction.as_str(),
            &date_key(self.period.start),
            &date_key(self.period.end),
        ])
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.from == self.to {
            return Err("一个人不能和自己建立关系".to_owned());
        }
        check_single_line("关系标签", &self.label, MAX_LABEL_CHARS)?;
        if self.direction == RelationDirection::Symmetric && self.from > self.to {
            return Err("无向关系的两端没有按固定顺序保存".to_owned());
        }
        self.period.validate()?;
        if self.note.chars().count() > MAX_NOTE_CHARS {
            return Err(format!("备注不能超过 {MAX_NOTE_CHARS} 个字符"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub layout: LayoutKind,
    pub person: PersonId,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PinKey {
    pub layout: LayoutKind,
    pub person: PersonId,
}

impl Pin {
    pub fn point(self) -> crate::viewport::Point {
        crate::viewport::Point { x: self.x, y: self.y }
    }

    pub fn key(&self) -> PinKey {
        PinKey {
            layout: self.layout,
            person: self.person,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.x.is_finite()
            || !self.y.is_finite()
            || self.x.abs() > 1_000_000.0
            || self.y.abs() > 1_000_000.0
        {
            return Err("手工位置必须是有限且不太大的坐标".to_owned());
        }
        Ok(())
    }
}

fn date_key(date: Option<PartialDate>) -> String {
    date.map(|date| date.to_string()).unwrap_or_default()
}

fn key_parts(parts: &[&str]) -> String {
    serde_json::to_string(parts).expect("serializing string slices cannot fail")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_round_trip_through_storage_keys() {
        for gender in Gender::ALL {
            assert_eq!(gender.as_str().parse::<Gender>().unwrap(), *gender);
        }
        assert_eq!(ParentNature::Adoptive.label_zh(), "收养");
        assert_eq!("family".parse::<LayoutKind>().unwrap(), LayoutKind::Family);
        assert!("nope".parse::<Gender>().is_err());
    }

    #[test]
    fn dedupe_keys_ignores_note_but_separates_periods() {
        let a = PersonId::new();
        let b = PersonId::new();
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        let now = Utc::now();
        let mut fact = PartnerFact {
            id: FactId::new(),
            a,
            b,
            nature: PartnerNature::Marriage,
            status: PartnerStatus::Ongoing,
            period: Period::default(),
            note: String::new(),
            created_at: now,
            updated_at: now,
        };
        let first = fact.dedupe_key();
        fact.note = "不同的备注".to_owned();
        assert_eq!(first, fact.dedupe_key());
        fact.period.start = Some("2010".parse().unwrap());
        assert_ne!(first, fact.dedupe_key());
    }
}
