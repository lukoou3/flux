use chrono::{Datelike, NaiveDate, NaiveDateTime};

use crate::core::{DataType, GenericRow, RowRef, Schema, Value};
use crate::error::{Error, Result};
use crate::format::Decoder;

pub struct CsvDecoder {
    schema: Schema,
    record: csv::ByteRecord,
}

impl CsvDecoder {
    pub fn new(schema: Schema) -> Self {
        Self {
            schema,
            record: csv::ByteRecord::new(),
        }
    }

    fn decode_value(&self, index: usize, bytes: &[u8]) -> Result<Value> {
        if bytes.is_empty() {
            return Ok(Value::Null);
        }

        let field = self.schema.field(index);
        let text = std::str::from_utf8(bytes)
            .map_err(|err| Error::message(format!("csv field '{}' is not valid utf-8: {err}", field.name)))?;

        match field.data_type {
            DataType::Null => {
                if text.eq_ignore_ascii_case("null") {
                    Ok(Value::Null)
                } else {
                    Err(Error::message(format!("field '{}' expects null, got '{text}'", field.name)))
                }
            }
            DataType::Int => text
                .parse::<i32>()
                .map(Value::Int)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as int: {err}", field.name))),
            DataType::Long => text
                .parse::<i64>()
                .map(Value::Long)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as long: {err}", field.name))),
            DataType::Float => text
                .parse::<f32>()
                .map(Value::Float)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as float: {err}", field.name))),
            DataType::Double => text
                .parse::<f64>()
                .map(Value::Double)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as double: {err}", field.name))),
            DataType::Boolean => text
                .parse::<bool>()
                .map(Value::Boolean)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as boolean: {err}", field.name))),
            DataType::String => Ok(Value::string(text)),
            DataType::Date => parse_date_value(text)
                .map(Value::Int)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as date: {err}", field.name))),
            DataType::Timestamp => parse_timestamp_value(text)
                .map(Value::Long)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as timestamp: {err}", field.name))),
            DataType::Binary => Ok(Value::binary(bytes.to_vec())),
            DataType::Array(_) | DataType::Struct(_) => Err(Error::message(format!(
                "csv decoder does not support complex field '{}' of type {} yet",
                field.name, field.data_type
            ))),
        }
    }
}

fn parse_date_value(text: &str) -> Result<i32> {
    if let Ok(days) = text.parse::<i32>() {
        return Ok(days);
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map(|date| date.num_days_from_ce())
        .map_err(|err| Error::message(err.to_string()))
}

fn parse_timestamp_value(text: &str) -> Result<i64> {
    if let Ok(micros) = text.parse::<i64>() {
        return Ok(micros);
    }
    for format in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(timestamp) = NaiveDateTime::parse_from_str(text, format) {
            return Ok(timestamp.and_utc().timestamp_micros());
        }
    }
    Err(Error::message(format!("invalid timestamp '{text}'")))
}

impl Decoder for CsvDecoder {
    fn decode(&mut self, bytes: &[u8]) -> Result<RowRef> {
        self.record.clear();
        csv::ReaderBuilder::new()
            .has_headers(false)
            .from_reader(bytes)
            .read_byte_record(&mut self.record)
            .map_err(|err| Error::message(format!("failed to parse csv record: {err}")))?;

        if self.record.len() != self.schema.len() {
            return Err(Error::message(format!(
                "csv field count mismatch: expected {}, got {}",
                self.schema.len(),
                self.record.len()
            )));
        }

        let mut values = Vec::with_capacity(self.schema.len());
        for (index, field) in self.record.iter().enumerate() {
            values.push(self.decode_value(index, field)?);
        }
        Ok(GenericRow::new(values).into_row_ref())
    }
}

#[cfg(test)]
mod tests {
    use crate::core::parse_schema;
    use crate::format::Decoder;

    use super::*;

    #[test]
    fn decode_csv_row() {
        let schema = parse_schema("id int, name string, active boolean").unwrap();
        let mut decoder = CsvDecoder::new(schema);
        let row = decoder.decode(b"1,Alice,true").unwrap();
        assert_eq!(row.get_int(0).unwrap(), 1);
        assert_eq!(row.get_string(1).unwrap(), "Alice");
        assert!(row.get_boolean(2).unwrap());
    }

    #[test]
    fn decode_quoted_csv_row() {
        let schema = parse_schema("id int, name string").unwrap();
        let mut decoder = CsvDecoder::new(schema);
        let row = decoder.decode(br#"1,"Alice, Bob""#).unwrap();
        assert_eq!(row.get_string(1).unwrap(), "Alice, Bob");
    }

    #[test]
    fn decode_date_timestamp_binary_row() {
        let schema = parse_schema("d date, ts timestamp, raw binary").unwrap();
        let mut decoder = CsvDecoder::new(schema);
        let row = decoder.decode(b"2024-01-02,2024-01-02 03:04:05,abc").unwrap();

        assert!(row.get_int(0).unwrap() > 0);
        assert!(row.get_long(1).unwrap() > 0);
        assert_eq!(row.get_binary(2).unwrap(), b"abc");
    }
}
