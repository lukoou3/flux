use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde_json::Value as JsonValue;

use crate::core::{DataType, Field, GenericRow, RowRef, Schema, Value};
use crate::error::{Error, Result};
use crate::format::Decoder;

pub struct JsonDecoder {
    schema: Schema,
}

impl JsonDecoder {
    pub fn new(schema: Schema) -> Self {
        Self { schema }
    }
}

impl Decoder for JsonDecoder {
    fn decode(&mut self, bytes: &[u8]) -> Result<RowRef> {
        let value = serde_json::from_slice::<JsonValue>(bytes)?;
        let object = value
            .as_object()
            .ok_or_else(|| Error::message("json decoder expects one object per row"))?;

        let mut values = Vec::with_capacity(self.schema.len());
        for field in self.schema.fields() {
            let value = object.get(&field.name).unwrap_or(&JsonValue::Null);
            values.push(
                decode_typed_value(&field.data_type, value)
                    .map_err(|err| Error::message(format!("failed to decode json field '{}': {err}", field.name)))?,
            );
        }
        Ok(GenericRow::new(values).into_row_ref())
    }
}

fn decode_typed_value(data_type: &DataType, value: &JsonValue) -> Result<Value> {
    if value.is_null() {
        return Ok(Value::Null);
    }

    match data_type {
        DataType::Null => Err(Error::message(format!("expected null, got {value}"))),
        DataType::Int => json_i64(value)
            .and_then(|value| i32::try_from(value).map_err(|err| Error::message(format!("int value out of range: {err}"))))
            .map(Value::Int),
        DataType::Long => json_i64(value).map(Value::Long),
        DataType::Float => json_f64(value).map(|value| Value::Float(value as f32)),
        DataType::Double => json_f64(value).map(Value::Double),
        DataType::Boolean => value
            .as_bool()
            .map(Value::Boolean)
            .ok_or_else(|| Error::message(format!("expected boolean, got {value}"))),
        DataType::String => value
            .as_str()
            .map(Value::string)
            .ok_or_else(|| Error::message(format!("expected string, got {value}"))),
        DataType::Date => decode_date(value).map(Value::Int),
        DataType::Timestamp => decode_timestamp(value).map(Value::Long),
        DataType::Binary => decode_binary(value).map(Value::binary),
        DataType::Array(element_type) => value
            .as_array()
            .ok_or_else(|| Error::message(format!("expected array, got {value}")))?
            .iter()
            .map(|value| decode_typed_value(element_type, value))
            .collect::<Result<Vec<_>>>()
            .map(Value::array),
        DataType::Struct(fields) => decode_struct(fields, value),
    }
}

fn json_i64(value: &JsonValue) -> Result<i64> {
    value
        .as_i64()
        .ok_or_else(|| Error::message(format!("expected integer number, got {value}")))
}

fn json_f64(value: &JsonValue) -> Result<f64> {
    value
        .as_f64()
        .ok_or_else(|| Error::message(format!("expected number, got {value}")))
}

fn decode_date(value: &JsonValue) -> Result<i32> {
    if let Some(value) = value.as_i64() {
        return i32::try_from(value).map_err(|err| Error::message(format!("date value out of range: {err}")));
    }
    let text = value
        .as_str()
        .ok_or_else(|| Error::message(format!("expected date string or integer days, got {value}")))?;
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map(|date| date.num_days_from_ce())
        .map_err(|err| Error::message(err.to_string()))
}

fn decode_timestamp(value: &JsonValue) -> Result<i64> {
    if let Some(value) = value.as_i64() {
        return Ok(value);
    }
    let text = value
        .as_str()
        .ok_or_else(|| Error::message(format!("expected timestamp string or integer micros, got {value}")))?;
    for format in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(timestamp) = NaiveDateTime::parse_from_str(text, format) {
            return Ok(timestamp.and_utc().timestamp_micros());
        }
    }
    Err(Error::message(format!("invalid timestamp '{text}'")))
}

fn decode_binary(value: &JsonValue) -> Result<Vec<u8>> {
    if let Some(text) = value.as_str() {
        return Ok(text.as_bytes().to_vec());
    }
    value
        .as_array()
        .ok_or_else(|| Error::message(format!("expected binary string or byte array, got {value}")))?
        .iter()
        .map(|value| {
            let byte = json_i64(value)?;
            u8::try_from(byte).map_err(|err| Error::message(format!("byte value out of range: {err}")))
        })
        .collect()
}

fn decode_struct(fields: &[Field], value: &JsonValue) -> Result<Value> {
    let object = value
        .as_object()
        .ok_or_else(|| Error::message(format!("expected struct object, got {value}")))?;
    let mut values = Vec::with_capacity(fields.len());
    for field in fields {
        let value = object.get(&field.name).unwrap_or(&JsonValue::Null);
        values.push(decode_typed_value(&field.data_type, value)?);
    }
    Ok(Value::struct_from_values(values))
}

#[cfg(test)]
mod tests {
    use crate::core::parse_schema;
    use crate::format::Decoder;

    use super::*;

    #[test]
    fn decode_json_row() {
        let schema = parse_schema("id int, name string, active boolean").unwrap();
        let mut decoder = JsonDecoder::new(schema);
        let row = decoder.decode(br#"{"id":1,"name":"Alice","active":true}"#).unwrap();

        assert_eq!(row.get_int(0).unwrap(), 1);
        assert_eq!(row.get_string(1).unwrap(), "Alice");
        assert!(row.get_boolean(2).unwrap());
    }

    #[test]
    fn decode_date_timestamp_binary_row() {
        let schema = parse_schema("d date, ts timestamp, raw binary").unwrap();
        let mut decoder = JsonDecoder::new(schema);
        let row = decoder
            .decode(br#"{"d":"2024-01-02","ts":"2024-01-02 03:04:05","raw":[1,2]}"#)
            .unwrap();

        assert!(row.get_int(0).unwrap() > 0);
        assert!(row.get_long(1).unwrap() > 0);
        assert_eq!(row.get_binary(2).unwrap(), &[1, 2]);
    }

    #[test]
    fn decode_complex_json_row() {
        let schema = parse_schema("tags array<string>, profile struct<age:int,name:string>").unwrap();
        let mut decoder = JsonDecoder::new(schema);
        let row = decoder
            .decode(br#"{"tags":["red","blue"],"profile":{"age":20,"name":"Alice"}}"#)
            .unwrap();

        assert_eq!(row.get_array(0).unwrap(), &[Value::string("red"), Value::string("blue")]);
        let profile = row.get_struct(1).unwrap();
        assert_eq!(profile.get_int(0).unwrap(), 20);
        assert_eq!(profile.get_string(1).unwrap(), "Alice");
    }
}
