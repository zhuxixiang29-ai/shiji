//! 本地日历日与周次的公共计算：计划、周报、日记共用，避免各写一份。

use crate::db::{AppError, CmdResult};
use chrono::{Datelike, Duration, NaiveDate};

/// `YYYY-MM-DD` → 本地日历日。
pub fn parse_day(date: &str) -> CmdResult<NaiveDate> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|_| AppError("日期格式应为 YYYY-MM-DD".into()))
}

/// 该日期所在周的周一（周一为一周第一天）。
pub fn monday_of(date: &str) -> CmdResult<NaiveDate> {
    let d = parse_day(date)?;
    Ok(d - Duration::days(d.weekday().num_days_from_monday() as i64))
}

/// 周一 → 周日。
pub fn week_end(monday: NaiveDate) -> NaiveDate {
    monday + Duration::days(6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monday_of_midweek_and_cross_year() {
        assert_eq!(
            monday_of("2026-12-02").unwrap().to_string(),
            "2026-11-30".to_string()
        );
        // 2027-01-01 是周五，所在周从 2026-12-28 开始
        assert_eq!(
            monday_of("2027-01-01").unwrap().to_string(),
            "2026-12-28".to_string()
        );
    }

    #[test]
    fn bad_date_is_rejected() {
        assert!(parse_day("2026/12/01").is_err());
        assert!(parse_day("2026-13-01").is_err());
    }
}
