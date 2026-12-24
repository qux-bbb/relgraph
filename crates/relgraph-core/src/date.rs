use std::{fmt, str::FromStr};

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DateError {
    #[error("日期不能为空")]
    Empty,
    #[error("日期格式应为 YYYY、YYYY-MM 或 YYYY-MM-DD：{0}")]
    BadFormat(String),
    #[error("日期不存在：{0}")]
    Invalid(String),
}

/// A calendar date that may be known only to the year or month.
///
/// Values are intentionally not converted to timestamps: "1987" means the
/// calendar year 1987, not an instant in a particular timezone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PartialDate {
    year: i32,
    month: Option<u8>,
    day: Option<u8>,
}

impl PartialDate {
    pub fn new(year: i32, month: Option<u8>, day: Option<u8>) -> Result<Self, DateError> {
        if !(1..=9999).contains(&year) {
            return Err(DateError::Invalid(format!("{year:04}")));
        }
        if let Some(month) = month
            && !(1..=12).contains(&month)
        {
            return Err(DateError::Invalid(format!("{year:04}-{month:02}")));
        }
        if day.is_some() && month.is_none() {
            return Err(DateError::BadFormat(format!("{year:04}")));
        }
        if let (Some(month), Some(day)) = (month, day)
            && NaiveDate::from_ymd_opt(year, u32::from(month), u32::from(day)).is_none()
        {
            return Err(DateError::Invalid(format!("{year:04}-{month:02}-{day:02}")));
        }
        Ok(Self { year, month, day })
    }

    pub fn year(self) -> i32 {
        self.year
    }

    pub fn month(self) -> Option<u8> {
        self.month
    }

    pub fn day(self) -> Option<u8> {
        self.day
    }

    /// First possible calendar day represented by this value.
    pub fn earliest(self) -> NaiveDate {
        NaiveDate::from_ymd_opt(
            self.year,
            u32::from(self.month.unwrap_or(1)),
            u32::from(self.day.unwrap_or(1)),
        )
        .expect("PartialDate is always validated before construction")
    }

    /// Last possible calendar day represented by this value.
    pub fn latest(self) -> NaiveDate {
        let month = self.month.unwrap_or(12);
        let day = self.day.unwrap_or_else(|| days_in_month(self.year, month));
        NaiveDate::from_ymd_opt(self.year, u32::from(month), u32::from(day))
            .expect("PartialDate is always validated before construction")
    }

    pub fn is_full(self) -> bool {
        self.day.is_some()
    }
}

fn days_in_month(year: i32, month: u8) -> u8 {
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, u32::from(month + 1), 1)
    }
    .expect("validated year and month");
    (next - chrono::Days::new(1)).day() as u8
}

impl FromStr for PartialDate {
    type Err = DateError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = value.trim();
        if value.is_empty() {
            return Err(DateError::Empty);
        }
        let bad_format = || DateError::BadFormat(value.to_owned());
        let negative = value.starts_with('-');
        let body = value.strip_prefix('-').unwrap_or(value);
        let parts: Vec<&str> = body.split('-').collect();
        if negative || !(1..=3).contains(&parts.len()) || parts.iter().any(|part| part.is_empty()) {
            return Err(bad_format());
        }
        if parts
            .iter()
            .any(|part| !part.bytes().all(|byte| byte.is_ascii_digit()))
        {
            return Err(bad_format());
        }
        if parts[0].len() > 4 {
            return Err(bad_format());
        }
        let year: i32 = parts[0].parse().map_err(|_| bad_format())?;
        let month = parts
            .get(1)
            .map(|part| part.parse::<u8>().map_err(|_| bad_format()))
            .transpose()?;
        let day = parts
            .get(2)
            .map(|part| part.parse::<u8>().map_err(|_| bad_format()))
            .transpose()?;
        Self::new(year, month, day)
    }
}

impl fmt::Display for PartialDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}", self.year)?;
        if let Some(month) = self.month {
            write!(f, "-{month:02}")?;
            if let Some(day) = self.day {
                write!(f, "-{day:02}")?;
            }
        }
        Ok(())
    }
}

impl Serialize for PartialDate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for PartialDate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        value.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_partial_dates() {
        assert_eq!("1958".parse::<PartialDate>().unwrap().to_string(), "1958");
        assert_eq!("1958-6".parse::<PartialDate>().unwrap().to_string(), "1958-06");
        assert_eq!(
            "2024-02-29".parse::<PartialDate>().unwrap().to_string(),
            "2024-02-29"
        );
        assert!("2023-02-29".parse::<PartialDate>().is_err());
        assert!("1958-13".parse::<PartialDate>().is_err());
        assert!("1958-06-01-extra".parse::<PartialDate>().is_err());
        assert!("".parse::<PartialDate>().is_err());
        assert!("abcd".parse::<PartialDate>().is_err());
    }

    #[test]
    fn interval_bounds_cover_unknown_parts() {
        let year = "1990".parse::<PartialDate>().unwrap();
        assert_eq!(year.earliest(), NaiveDate::from_ymd_opt(1990, 1, 1).unwrap());
        assert_eq!(year.latest(), NaiveDate::from_ymd_opt(1990, 12, 31).unwrap());
        let december = "1990-12".parse::<PartialDate>().unwrap();
        assert_eq!(december.earliest(), NaiveDate::from_ymd_opt(1990, 12, 1).unwrap());
        assert_eq!(december.latest(), NaiveDate::from_ymd_opt(1990, 12, 31).unwrap());
    }

    #[test]
    fn serializes_as_calendar_text() {
        let date = "1987-06".parse::<PartialDate>().unwrap();
        let json = serde_json::to_string(&date).unwrap();
        assert_eq!(json, "\"1987-06\"");
        assert_eq!(serde_json::from_str::<PartialDate>(&json).unwrap(), date);
    }
}
