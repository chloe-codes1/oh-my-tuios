use std::{env, str::FromStr};

use anyhow::{Context, Result, bail};
use jiff::{
    Timestamp, ZonedDateTime,
    civil::{Date, DateTime},
    tz::TimeZone,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum When {
    Day(Date),
    At(ZonedDateTime),
}

impl When {
    pub(crate) fn parse(text: &str, zone: &TimeZone) -> Result<Self> {
        let bytes = text.as_bytes();
        let dated = bytes.len() >= 10 && bytes[4] == b'-' && bytes[7] == b'-';
        let timed = bytes.len() >= 16 && matches!(bytes[10], b'T' | b' ') && bytes[13] == b':';
        if !dated || !(bytes.len() == 10 || timed) || text.contains('[') {
            bail!("expected an ISO date or date and time");
        }
        let context = "expected an ISO date or date and time";
        if bytes.len() == 10 {
            return Ok(Self::Day(Date::from_str(text).context(context)?));
        }
        if let Ok(moment) = Timestamp::from_str(text) {
            return Ok(Self::At(moment.to_zoned_datetime(zone.clone())));
        }
        let local = DateTime::from_str(text).context(context)?;
        Ok(Self::At(local.to_zoned_datetime(zone.clone()).context(context)?))
    }

    pub(crate) fn date(&self) -> Date {
        match self {
            Self::Day(day) => *day,
            Self::At(moment) => moment.date(),
        }
    }

    pub(crate) fn has_come(&self, now: &ZonedDateTime) -> bool {
        match self {
            Self::Day(day) => now.date() >= *day,
            Self::At(moment) => now >= moment,
        }
    }

    pub(crate) fn is_ahead(text: &str, now: &ZonedDateTime) -> bool {
        Self::parse(text, now.time_zone()).is_ok_and(|when| !when.has_come(now))
    }

    pub(crate) fn is_over(&self, now: &ZonedDateTime) -> bool {
        match self {
            Self::Day(day) => now.date() > *day,
            Self::At(moment) => now > moment,
        }
    }

    pub(crate) fn start(&self, zone: &TimeZone) -> Result<ZonedDateTime> {
        match self {
            Self::Day(day) => Ok(day.to_zoned_datetime(zone.clone())?),
            Self::At(moment) => Ok(moment.clone()),
        }
    }

    pub(crate) fn end(&self, zone: &TimeZone) -> Result<ZonedDateTime> {
        match self {
            Self::Day(day) => Ok(day.at(23, 59, 59, 0).to_zoned_datetime(zone.clone())?),
            Self::At(moment) => Ok(moment.clone()),
        }
    }
}

/// The current time. `BOSS_NOW` replaces it, so that previews and tests can pick a moment.
pub(crate) fn now(zone: &TimeZone) -> Result<ZonedDateTime> {
    match env::var("BOSS_NOW") {
        Ok(text) if !text.is_empty() => When::parse(&text, zone)?.start(zone),
        _ => Ok(Timestamp::now().to_zoned_datetime(zone.clone())),
    }
}

pub(crate) fn stamp(moment: &ZonedDateTime) -> String {
    moment.strftime("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone() -> TimeZone {
        TimeZone::get("Asia/Seoul").unwrap()
    }

    fn at(text: &str) -> ZonedDateTime {
        When::parse(text, &zone()).unwrap().start(&zone()).unwrap()
    }

    #[test]
    fn accepts_dates_and_times_with_or_without_an_offset() {
        assert_eq!(at("2026-11-30T15:59Z"), at("2026-12-01T00:59"));
        assert_eq!(at("2026-12-01T09:00:00-08:00"), at("2026-12-01 17:00Z"));
        assert!(matches!(When::parse("2028-02-29", &zone()).unwrap(), When::Day(_)));
    }

    #[test]
    fn refuses_impossible_dates_and_other_formats() {
        for text in ["2027-02-29", "20261130", "tomorrow", "2026-11-30T25:00", "2026-11-30T1", ""] {
            assert!(When::parse(text, &zone()).is_err(), "{text}");
        }
    }

    #[test]
    fn a_day_is_due_all_day_and_over_the_next_day() {
        let day = When::parse("2026-11-30", &zone()).unwrap();
        assert!(day.has_come(&at("2026-11-30T00:00")));
        assert!(!day.is_over(&at("2026-11-30T23:59")));
        assert!(day.is_over(&at("2026-12-01T00:00")));
    }
}
