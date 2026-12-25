//! Core scientific data models shared across format adapters and plot engines.

mod array;
mod dataset;
mod dtype;
pub mod selection;
mod variable;

pub use array::{CoordinateAxis, DataArray, DataMask};
pub use dataset::{AttributeValue, Dataset, DatasetFormat, DatasetId, Dimension, GroupNode};
pub use dtype::DType;
pub use selection::{DimSel, DimensionSelection, SelectionError, SliceResultKind};
pub use variable::VariableMetadata;

/// Format a filesystem modification time as `YYYY-MM-DD HH:MM:SS UTC`.
pub fn format_modified_time(time: std::time::SystemTime) -> String {
    let Ok(elapsed) = time.duration_since(std::time::UNIX_EPOCH) else {
        return "before 1970-01-01".into();
    };
    let secs = elapsed.as_secs();
    let days = secs / 86_400;
    let tod = secs % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    let hour = tod / 3_600;
    let minute = (tod % 3_600) / 60;
    let second = tod % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    // Howard Hinnant's civil-from-days, Unix epoch.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

#[cfg(test)]
mod time_format_tests {
    use super::format_modified_time;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn formats_unix_epoch() {
        assert_eq!(format_modified_time(UNIX_EPOCH), "1970-01-01 00:00:00 UTC");
    }

    #[test]
    fn formats_a_known_instant() {
        let time = UNIX_EPOCH + Duration::from_secs(1_798_164_254);
        assert_eq!(format_modified_time(time), "2026-12-25 02:04:14 UTC");
    }
}
