use std::collections::HashMap;
use std::fmt::Formatter;

use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde::Deserializer as SerdeDeserializer;
use serde::de::MapAccess;
use serde_json::Value as JsonValue;

use crate::core::{DataType, Field, GenericRow, RowRef, Schema, Value};
use crate::error::{Error, Result};
use crate::format::Decoder;

#[derive(Debug)]
pub struct JsonDecoder {
    row_visitor: RowVisitor,
}

impl JsonDecoder {
    pub fn new(schema: Schema) -> Self {
        Self {
            row_visitor: RowVisitor::new(schema.fields().to_vec()),
        }
    }
}

impl Decoder for JsonDecoder {
    fn decode(&mut self, bytes: &[u8]) -> Result<RowRef> {
        self.row_visitor.row.fill_null();
        let mut deserializer = serde_json::Deserializer::from_slice(bytes);
        deserializer
            .deserialize_map(&mut self.row_visitor)
            .map_err(|err| Error::message(err.to_string()))?;
        Ok(self.row_visitor.row.clone().into_row_ref())
    }
}

#[derive(Debug, Clone)]
struct RowVisitor {
    field_types: HashMap<String, (usize, DataType)>,
    row: GenericRow,
}

impl RowVisitor {
    fn new(fields: Vec<Field>) -> Self {
        let mut field_types = HashMap::new();
        for (index, field) in fields.iter().enumerate() {
            field_types.insert(field.name.clone(), (index, field.data_type.clone()));
        }
        let row = GenericRow::new_with_size(fields.len());
        Self { field_types, row }
    }
}

impl<'de> serde::de::Visitor<'de> for &mut RowVisitor {
    type Value = ();

    fn expecting(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a json object")
    }

    fn visit_map<A>(self, mut visitor: A) -> std::result::Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        while let Some(key) = visitor.next_key::<String>()? {
            if let Some((index, data_type)) = self.field_types.get(&key) {
                let value = visitor.next_value::<JsonValue>()?;
                let value = decode_typed_value(data_type, &value).map_err(serde::de::Error::custom)?;
                self.row.update(*index, value);
            } else {
                visitor.next_value::<JsonValue>()?;
            }
        }
        Ok(())
    }
}

fn decode_typed_value(data_type: &DataType, value: &JsonValue) -> Result<Value> {
    if value.is_null() {
        return Ok(Value::Null);
    }

    match data_type {
        DataType::Null => Err(Error::message(format!("expected null, got {value}"))),
        DataType::Int => json_to_int(value),
        DataType::Long => json_to_long(value),
        DataType::Float => json_to_float(value),
        DataType::Double => json_to_double(value),
        DataType::Boolean => json_to_boolean(value),
        DataType::String => json_to_string(value),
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

fn json_to_int(value: &JsonValue) -> Result<Value> {
    match value {
        JsonValue::Bool(value) => Ok(Value::Int(if *value { 1 } else { 0 })),
        JsonValue::Number(value) => {
            if let Some(value) = value.as_i64() {
                i32::try_from(value)
                    .map(Value::Int)
                    .map_err(|err| Error::message(format!("int value out of range: {err}")))
            } else if let Some(value) = value.as_f64() {
                Ok(Value::Int(value as i32))
            } else {
                Ok(Value::Null)
            }
        }
        JsonValue::String(value) => value.parse::<i32>().map(Value::Int).or(Ok(Value::Null)),
        _ => Err(Error::message(format!("cannot convert json {value} to int"))),
    }
}

fn json_to_long(value: &JsonValue) -> Result<Value> {
    match value {
        JsonValue::Bool(value) => Ok(Value::Long(if *value { 1 } else { 0 })),
        JsonValue::Number(value) => {
            if let Some(value) = value.as_i64() {
                Ok(Value::Long(value))
            } else if let Some(value) = value.as_f64() {
                Ok(Value::Long(value as i64))
            } else {
                Ok(Value::Null)
            }
        }
        JsonValue::String(value) => value.parse::<i64>().map(Value::Long).or(Ok(Value::Null)),
        _ => Err(Error::message(format!("cannot convert json {value} to long"))),
    }
}

fn json_to_float(value: &JsonValue) -> Result<Value> {
    match value {
        JsonValue::Bool(value) => Ok(Value::Float(if *value { 1.0 } else { 0.0 })),
        JsonValue::Number(value) => {
            if let Some(value) = value.as_i64() {
                Ok(Value::Float(value as f32))
            } else if let Some(value) = value.as_f64() {
                Ok(Value::Float(value as f32))
            } else {
                Ok(Value::Null)
            }
        }
        JsonValue::String(value) => value.parse::<f32>().map(Value::Float).or(Ok(Value::Null)),
        _ => Err(Error::message(format!("cannot convert json {value} to float"))),
    }
}

fn json_to_double(value: &JsonValue) -> Result<Value> {
    match value {
        JsonValue::Bool(value) => Ok(Value::Double(if *value { 1.0 } else { 0.0 })),
        JsonValue::Number(value) => {
            if let Some(value) = value.as_i64() {
                Ok(Value::Double(value as f64))
            } else if let Some(value) = value.as_f64() {
                Ok(Value::Double(value))
            } else {
                Ok(Value::Null)
            }
        }
        JsonValue::String(value) => value.parse::<f64>().map(Value::Double).or(Ok(Value::Null)),
        _ => Err(Error::message(format!("cannot convert json {value} to double"))),
    }
}

fn json_to_boolean(value: &JsonValue) -> Result<Value> {
    match value {
        JsonValue::Bool(value) => Ok(Value::Boolean(*value)),
        JsonValue::Number(value) => {
            if let Some(value) = value.as_i64() {
                Ok(Value::Boolean(value != 0))
            } else if let Some(value) = value.as_f64() {
                Ok(Value::Boolean(value != 0.0))
            } else {
                Ok(Value::Null)
            }
        }
        JsonValue::String(value) => value.parse::<bool>().map(Value::Boolean).or(Ok(Value::Null)),
        _ => Err(Error::message(format!("cannot convert json {value} to boolean"))),
    }
}

fn json_to_string(value: &JsonValue) -> Result<Value> {
    match value {
        JsonValue::String(value) => Ok(Value::string(value.as_str())),
        JsonValue::Bool(_) | JsonValue::Number(_) | JsonValue::Array(_) | JsonValue::Object(_) => {
            Ok(Value::string(value.to_string()))
        }
        JsonValue::Null => Ok(Value::Null),
    }
}

fn json_i64(value: &JsonValue) -> Result<i64> {
    value
        .as_i64()
        .ok_or_else(|| Error::message(format!("expected integer number, got {value}")))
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

    #[test]
    fn decode_uses_retl_style_type_coercion() {
        let schema = parse_schema("i int, l long, f float, d double, b boolean, s string, bad_int int").unwrap();
        let mut decoder = JsonDecoder::new(schema);
        let row = decoder
            .decode(br#"{"i":true,"l":1.9,"f":"2.5","d":false,"b":2,"s":[1,2],"bad_int":"x"}"#)
            .unwrap();

        assert_eq!(row.get_int(0).unwrap(), 1);
        assert_eq!(row.get_long(1).unwrap(), 1);
        assert_eq!(row.get_float(2).unwrap(), 2.5);
        assert_eq!(row.get_double(3).unwrap(), 0.0);
        assert!(row.get_boolean(4).unwrap());
        assert_eq!(row.get_string(5).unwrap(), "[1,2]");
        assert!(row.is_null(6));
    }
}
