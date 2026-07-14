use std::fmt;
use std::time::Duration;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DurationValue(Duration);

impl DurationValue {
    pub fn seconds(seconds: u64) -> Self {
        Self(Duration::from_secs(seconds))
    }

    pub fn as_std(self) -> Duration {
        self.0
    }

    pub fn as_secs(self) -> u64 {
        self.0.as_secs()
    }

    pub fn as_days(self) -> Option<u64> {
        const MILLIS_PER_DAY: u128 = 24 * 60 * 60 * 1_000;
        let millis = self.0.as_millis();
        if millis % MILLIS_PER_DAY == 0 {
            u64::try_from(millis / MILLIS_PER_DAY).ok()
        } else {
            None
        }
    }
}

impl Default for DurationValue {
    fn default() -> Self {
        Self::seconds(0)
    }
}

impl<'de> Deserialize<'de> for DurationValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct DurationVisitor;

        impl Visitor<'_> for DurationVisitor {
            type Value = DurationValue;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a duration string such as 5s, 30m, 1h, 3d, or 1y")
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(DurationValue::seconds(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if value < 0 {
                    return Err(E::custom("duration must be non-negative"));
                }
                Ok(DurationValue::seconds(value as u64))
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                parse_duration(value).map_err(E::custom)
            }
        }

        deserializer.deserialize_any(DurationVisitor)
    }
}

impl Serialize for DurationValue {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&format_duration_value(*self))
    }
}

pub fn parse_duration(value: &str) -> Result<DurationValue, String> {
    let text = value.trim();
    if text.is_empty() {
        return Err("duration is empty".to_string());
    }

    let split_at = text.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(text.len());
    let number = &text[..split_at];
    let suffix = text[split_at..].trim().to_ascii_lowercase();
    if number.is_empty() {
        return Err(format!("invalid duration: {value}"));
    }
    let amount: u64 = number.parse().map_err(|_| format!("invalid duration: {value}"))?;
    let factor: u64 = match suffix.as_str() {
        "ms" | "millisecond" | "milliseconds" => 1,
        "" | "s" | "second" | "seconds" => 1_000,
        "m" | "minute" | "minutes" => 60 * 1_000,
        "h" | "hour" | "hours" => 60 * 60 * 1_000,
        "d" | "day" | "days" => 24 * 60 * 60 * 1_000,
        "y" | "year" | "years" => 365 * 24 * 60 * 60 * 1_000,
        _ => return Err(format!("unsupported duration unit: {suffix}")),
    };
    let millis = amount
        .checked_mul(factor)
        .ok_or_else(|| format!("duration too large: {value}"))?;
    Ok(DurationValue(Duration::from_millis(millis)))
}

pub fn format_duration(value: Duration) -> String {
    let millis = value.as_millis();
    if millis == 0 {
        return "0s".to_string();
    }

    let units = [
        ("y", 365 * 24 * 60 * 60 * 1_000_u128),
        ("d", 24 * 60 * 60 * 1_000_u128),
        ("h", 60 * 60 * 1_000_u128),
        ("m", 60 * 1_000_u128),
        ("s", 1_000_u128),
        ("ms", 1_u128),
    ];
    for (suffix, factor) in units {
        if millis % factor == 0 {
            return format!("{}{}", millis / factor, suffix);
        }
    }
    format!("{millis}ms")
}

fn format_duration_value(value: DurationValue) -> String {
    format_duration(value.0)
}

#[cfg(test)]
mod tests {
    use super::{DurationValue, parse_duration};

    #[test]
    fn serialize_duration_uses_readable_units() {
        assert_eq!(serde_yaml::to_string(&DurationValue::seconds(30 * 60)).unwrap(), "30m\n");
        assert_eq!(serde_yaml::to_string(&DurationValue::seconds(60 * 60)).unwrap(), "1h\n");
    }

    #[test]
    fn parse_duration_round_trips_serialized_values() {
        let value = DurationValue::seconds(3 * 24 * 60 * 60);
        let text = serde_yaml::to_string(&value).unwrap();
        assert_eq!(parse_duration(text.trim()).unwrap(), value);
    }

    #[test]
    fn parse_duration_accepts_years_as_365_days() {
        assert_eq!(parse_duration("1y").unwrap(), DurationValue::seconds(365 * 24 * 60 * 60));
        assert_eq!(parse_duration("3Y").unwrap(), DurationValue::seconds(3 * 365 * 24 * 60 * 60));
        assert_eq!(serde_yaml::to_string(&DurationValue::seconds(365 * 24 * 60 * 60)).unwrap(), "1y\n");
    }

    #[test]
    fn parse_duration_accepts_long_unit_names() {
        assert_eq!(parse_duration("1 second").unwrap(), DurationValue::seconds(1));
        assert_eq!(parse_duration("2 minutes").unwrap(), DurationValue::seconds(2 * 60));
        assert_eq!(parse_duration("3 hours").unwrap(), DurationValue::seconds(3 * 60 * 60));
        assert_eq!(parse_duration("4 days").unwrap(), DurationValue::seconds(4 * 24 * 60 * 60));
        assert_eq!(parse_duration("5 years").unwrap(), DurationValue::seconds(5 * 365 * 24 * 60 * 60));
    }

    #[test]
    fn duration_as_days_requires_exact_whole_days() {
        assert_eq!(parse_duration("2d").unwrap().as_days(), Some(2));
        assert_eq!(parse_duration("48h").unwrap().as_days(), Some(2));
        assert_eq!(parse_duration("12h").unwrap().as_days(), None);
        assert_eq!(parse_duration("36h").unwrap().as_days(), None);
        assert_eq!(parse_duration("86400001ms").unwrap().as_days(), None);
    }

    #[test]
    fn parse_duration_rejects_overflowing_value_instead_of_panicking() {
        let err = parse_duration("1000000000000d").unwrap_err();
        assert_eq!(err, "duration too large: 1000000000000d");
    }
}
