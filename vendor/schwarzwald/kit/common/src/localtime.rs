//! The local day of an instant, under a fixed UTC offset.
//!
//! Instants are seconds since the Unix epoch in UTC. An offset is seconds east of UTC. A local day
//! is a count of days since 1970-01-01 in that offset, so day 0 is 1970-01-01 and day -1 is
//! 1969-12-31. There is no time zone database: the caller passes the offset that applies.
//! Arithmetic saturates at the ends of `i64`, so no input panics.

/// Seconds in a day.
pub const DAY: i64 = 86_400;

/// The wall-clock seconds of `instant` under `offset`.
#[must_use]
pub const fn local_time(instant: i64, offset: i32) -> i64 {
    instant.saturating_add(offset as i64)
}

/// The local day `instant` falls on under `offset`.
#[must_use]
pub const fn local_day(instant: i64, offset: i32) -> i64 {
    local_time(instant, offset).div_euclid(DAY)
}

/// The instant of local midnight at the start of `day` under `offset`.
#[must_use]
pub const fn day_start(day: i64, offset: i32) -> i64 {
    day.saturating_mul(DAY).saturating_sub(offset as i64)
}

/// The same rules over `chrono` types, for code that holds `DateTime<Utc>` and `NaiveDate`.
#[cfg(feature = "chrono")]
pub mod chrono_days {
    use chrono::{DateTime, FixedOffset, NaiveDate, Utc};

    /// The local calendar day `instant` falls on under `offset`.
    #[must_use]
    pub fn day_of(instant: DateTime<Utc>, offset: FixedOffset) -> NaiveDate {
        instant.with_timezone(&offset).date_naive()
    }

    /// The UTC instant of local midnight at the start of `day` under `offset`.
    #[must_use]
    pub fn start_of(day: NaiveDate, offset: FixedOffset) -> DateTime<Utc> {
        let days = day
            .signed_duration_since(DateTime::UNIX_EPOCH.date_naive())
            .num_days();
        DateTime::from_timestamp(super::day_start(days, offset.local_minus_utc()), 0)
            .unwrap_or(DateTime::<Utc>::MAX_UTC)
    }
}

#[cfg(test)]
mod tests {
    use crate::localtime::{DAY, day_start, local_day};

    /// 2025-08-31 is day 20_331, a Sunday.
    const AUG31: i64 = 20_331;
    const H: i32 = 3600;

    /// (instant, offset, expected day): the edge table both products rely on.
    const EDGES: &[(i64, i32, i64)] = &[
        // A task finished 23:30 on 31 August in Berlin (+2) is an August task, not September.
        (AUG31 * DAY + 21 * 3600 + 1800, 2 * H, AUG31),
        // The same instant in UTC.
        (AUG31 * DAY + 21 * 3600 + 1800, 0, AUG31),
        // Local midnight, one second either side, at +14 and -12.
        ((AUG31 + 1) * DAY - 14 * 3600, 14 * H, AUG31 + 1),
        ((AUG31 + 1) * DAY - 14 * 3600 - 1, 14 * H, AUG31),
        ((AUG31 + 1) * DAY + 12 * 3600, -12 * H, AUG31 + 1),
        ((AUG31 + 1) * DAY + 12 * 3600 - 1, -12 * H, AUG31),
        // A commit at 00:30 UTC from an author at -5 belongs to the day before.
        (AUG31 * DAY + 1800, -5 * H, AUG31 - 1),
        // Half-hour and quarter-hour offsets.
        (AUG31 * DAY - 5 * 3600 - 1800, 5 * H + 1800, AUG31),
        (AUG31 * DAY - 5 * 3600 - 2700 - 1, 5 * H + 2700, AUG31 - 1),
        // Before the epoch: day -1 is 1969-12-31, a Wednesday.
        (-1, 0, -1),
        (0, 0, 0),
        (-DAY, 0, -1),
        (-DAY - 1, 0, -2),
        // Saturation at the ends of i64 instead of a panic.
        (i64::MAX, 14 * H, i64::MAX.div_euclid(DAY)),
        (i64::MIN, -12 * H, i64::MIN.div_euclid(DAY)),
    ];

    #[test]
    fn the_edge_table_gives_the_expected_day() {
        for &(t, off, day) in EDGES {
            assert_eq!(local_day(t, off), day, "day of {t} at {off}");
        }
    }

    #[test]
    fn every_offset_from_minus_12_to_plus_14_starts_its_day_at_local_midnight() {
        for off in (-12 * H..=14 * H).step_by(900) {
            for day in [-1, 0, AUG31] {
                let start = day_start(day, off);
                assert_eq!(local_day(start, off), day, "start of {day} at {off}");
                assert_eq!(
                    local_day(start - 1, off),
                    day - 1,
                    "second before {day} at {off}"
                );
            }
        }
    }

    #[cfg(feature = "chrono")]
    #[test]
    fn the_chrono_view_agrees_with_the_integer_core() {
        use chrono::{DateTime, FixedOffset, NaiveDate};

        use crate::localtime::chrono_days::{day_of, start_of};
        for &(t, off, day) in EDGES.iter().filter(|e| e.0.unsigned_abs() < 1 << 40) {
            let expected =
                NaiveDate::from_num_days_from_ce_opt(i32::try_from(day).expect("day") + 719_163);
            let offset = FixedOffset::east_opt(off).expect("offset");
            let instant = DateTime::from_timestamp(t, 0).expect("instant");
            assert_eq!(Some(day_of(instant, offset)), expected, "{t} at {off}");
            let start = start_of(expected.expect("date"), offset);
            assert_eq!(start.timestamp(), day_start(day, off));
        }
    }
}
