use std::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct StorageSize(u64);

impl StorageSize {
    pub fn bytes(bytes: u64) -> Self {
        Self(bytes)
    }

    pub fn kb(value: u64) -> Self {
        Self(value * 1024)
    }

    pub fn mb(value: u64) -> Self {
        Self(value * 1024_u64.pow(2))
    }

    pub fn gb(value: u64) -> Self {
        Self(value * 1024_u64.pow(3))
    }

    pub fn tb(value: u64) -> Self {
        Self(value * 1024_u64.pow(4))
    }

    pub fn as_bytes(self) -> u64 {
        self.0
    }
}

impl Default for StorageSize {
    fn default() -> Self {
        Self(0)
    }
}

impl<'de> Deserialize<'de> for StorageSize {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct SizeVisitor;

        impl Visitor<'_> for SizeVisitor {
            type Value = StorageSize;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a size string such as 10M, 1G, 256MiB, or a byte integer")
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(StorageSize::bytes(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if value < 0 {
                    return Err(E::custom("size must be non-negative"));
                }
                Ok(StorageSize::bytes(value as u64))
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                parse_size(value).map_err(E::custom)
            }
        }

        deserializer.deserialize_any(SizeVisitor)
    }
}

impl Serialize for StorageSize {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&format_size(*self))
    }
}

pub fn parse_size(value: &str) -> Result<StorageSize, String> {
    let text = value.trim();
    if text.is_empty() {
        return Err("size is empty".to_string());
    }

    let split_at = text.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(text.len());
    let number = &text[..split_at];
    let suffix = text[split_at..].trim().to_ascii_lowercase();
    if number.is_empty() {
        return Err(format!("invalid size: {value}"));
    }
    let amount: u64 = number.parse().map_err(|_| format!("invalid size: {value}"))?;
    let factor = match suffix.as_str() {
        "" | "b" => 1,
        "k" | "kb" | "kib" => StorageSize::kb(1).as_bytes(),
        "m" | "mb" | "mib" => StorageSize::mb(1).as_bytes(),
        "g" | "gb" | "gib" => StorageSize::gb(1).as_bytes(),
        "t" | "tb" | "tib" => StorageSize::tb(1).as_bytes(),
        _ => return Err(format!("unsupported size unit: {suffix}")),
    };
    let bytes = amount.checked_mul(factor).ok_or_else(|| format!("size too large: {value}"))?;
    Ok(StorageSize(bytes))
}

const STORAGE_UNITS: [(&str, u64); 4] = [
    ("T", 1024_u64.pow(4)),
    ("G", 1024_u64.pow(3)),
    ("M", 1024_u64.pow(2)),
    ("K", 1024_u64),
];

pub fn format_size(value: StorageSize) -> String {
    let bytes = value.as_bytes();
    for (suffix, factor) in STORAGE_UNITS {
        if bytes != 0 && bytes % factor == 0 {
            return format!("{}{}", bytes / factor, suffix);
        }
    }
    format!("{bytes}B")
}

pub fn format_bytes(bytes: u64) -> String {
    for (suffix, factor) in STORAGE_UNITS {
        if bytes >= factor {
            let value = bytes as f64 / factor as f64;
            return if value.fract() == 0.0 {
                format!("{value:.0}{suffix}")
            } else {
                format!("{value:.2}{suffix}")
            };
        }
    }
    format!("{bytes}B")
}

#[cfg(test)]
mod tests {
    use super::{StorageSize, parse_size};

    #[test]
    fn storage_size_unit_constructors_use_binary_units() {
        assert_eq!(StorageSize::kb(1).as_bytes(), 1024);
        assert_eq!(StorageSize::mb(1).as_bytes(), 1024_u64.pow(2));
        assert_eq!(StorageSize::gb(1).as_bytes(), 1024_u64.pow(3));
        assert_eq!(StorageSize::tb(1).as_bytes(), 1024_u64.pow(4));
    }

    #[test]
    fn parse_size_matches_unit_constructors() {
        assert_eq!(parse_size("10M").unwrap(), StorageSize::mb(10));
        assert_eq!(parse_size("2G").unwrap(), StorageSize::gb(2));
    }

    #[test]
    fn parse_size_rejects_overflowing_value_instead_of_panicking() {
        let err = parse_size("20000000000000G").unwrap_err();
        assert_eq!(err, "size too large: 20000000000000G");
    }

    #[test]
    fn serialize_storage_size_uses_readable_units() {
        assert_eq!(serde_yaml::to_string(&StorageSize::gb(10)).unwrap(), "10G\n");
        assert_eq!(serde_yaml::to_string(&StorageSize::mb(256)).unwrap(), "256M\n");
        assert_eq!(serde_yaml::to_string(&StorageSize::bytes(123)).unwrap(), "123B\n");
    }
}
