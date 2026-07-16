use serde_json::Value as JsonValue;

use crate::core::{DataType, Field, Row, Schema, Value};
use crate::error::{Error, Result};
use crate::format::Encoder;

pub struct JsonEncoder {
    schema: Schema,
    pretty: bool,
    write_null: bool,
    buffer: Vec<u8>,
}

impl JsonEncoder {
    pub fn new(schema: Schema) -> Self {
        Self {
            schema,
            pretty: false,
            write_null: false,
            buffer: Vec::new(),
        }
    }

    pub fn pretty(mut self, pretty: bool) -> Self {
        self.pretty = pretty;
        self
    }

    pub fn write_null(mut self, write_null: bool) -> Self {
        self.write_null = write_null;
        self
    }

    fn encode_value(&self, index: usize, value: &Value) -> Result<JsonValue> {
        let field = self.schema.field(index);
        encode_typed_value(&field.data_type, value)
            .map_err(|err| Error::message(format!("failed to encode field '{}': {err}", field.name)))
    }
}

fn encode_typed_value(data_type: &DataType, value: &Value) -> Result<JsonValue> {
    if value.is_null() {
        return Ok(JsonValue::Null);
    }

    match (data_type, value) {
        (DataType::Int, Value::Int(value)) => Ok(JsonValue::from(*value)),
        (DataType::Long, Value::Long(value)) => Ok(JsonValue::from(*value)),
        (DataType::Float, Value::Float(value)) => Ok(JsonValue::from(*value)),
        (DataType::Double, Value::Double(value)) => Ok(JsonValue::from(*value)),
        (DataType::Boolean, Value::Boolean(value)) => Ok(JsonValue::from(*value)),
        (DataType::String, Value::String(value)) => Ok(JsonValue::from(value.as_str())),
        (DataType::Date, Value::Int(value)) => Ok(JsonValue::from(format_date(*value)?)),
        (DataType::Timestamp, Value::Long(value)) => Ok(JsonValue::from(format_timestamp(*value)?)),
        (DataType::Binary, Value::Binary(value)) => {
            Ok(JsonValue::Array(value.iter().map(|byte| JsonValue::from(*byte)).collect()))
        }
        (DataType::Array(element_type), Value::Array(values)) => values
            .iter()
            .map(|value| encode_typed_value(element_type, value))
            .collect::<Result<Vec<_>>>()
            .map(JsonValue::Array),
        (DataType::Struct(fields), Value::Struct(row)) => encode_struct(fields, row.as_ref()),
        _ => Err(Error::message(format!("expects {data_type}, got {value:?}"))),
    }
}

fn encode_struct(fields: &[Field], row: &dyn Row) -> Result<JsonValue> {
    if row.len() != fields.len() {
        return Err(Error::message(format!(
            "struct field count mismatch: schema has {}, row has {}",
            fields.len(),
            row.len()
        )));
    }

    let mut object = serde_json::Map::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        object.insert(field.name.clone(), encode_typed_value(&field.data_type, row.get(index))?);
    }
    Ok(JsonValue::Object(object))
}

fn format_date(days: i32) -> Result<String> {
    chrono::NaiveDate::from_num_days_from_ce_opt(days)
        .map(|date| date.to_string())
        .ok_or_else(|| Error::message(format!("invalid date days value {days}")))
}

fn format_timestamp(micros: i64) -> Result<String> {
    chrono::DateTime::from_timestamp_micros(micros)
        .map(|timestamp| timestamp.format("%Y-%m-%d %H:%M:%S%.6f").to_string())
        .ok_or_else(|| Error::message(format!("invalid timestamp micros value {micros}")))
}

impl Encoder for JsonEncoder {
    fn encode(&mut self, row: &dyn Row) -> Result<&[u8]> {
        if row.len() != self.schema.len() {
            return Err(Error::message(format!(
                "row field count mismatch: schema has {}, row has {}",
                self.schema.len(),
                row.len()
            )));
        }

        let mut object = serde_json::Map::with_capacity(self.schema.len());
        for (index, field) in self.schema.fields().iter().enumerate() {
            if row.is_null(index) && !self.write_null {
                continue;
            }
            object.insert(field.name.clone(), self.encode_value(index, row.get(index))?);
        }

        self.buffer.clear();
        if self.pretty {
            serde_json::to_writer_pretty(&mut self.buffer, &JsonValue::Object(object))?;
        } else {
            serde_json::to_writer(&mut self.buffer, &JsonValue::Object(object))?;
        }
        Ok(self.buffer.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use crate::core::{GenericRow, Value, parse_schema};
    use crate::format::Encoder;

    use super::*;

    #[test]
    fn encode_json_row() {
        let schema = parse_schema("id int, name string, active boolean").unwrap();
        let mut encoder = JsonEncoder::new(schema);
        let row = GenericRow::new(vec![Value::int(1), Value::string("Alice"), Value::boolean(true)]);
        let bytes = encoder.encode(&row).unwrap();
        assert_eq!(bytes, br#"{"active":true,"id":1,"name":"Alice"}"#);
    }

    #[test]
    fn encode_omits_null_by_default_and_can_write_null() {
        let schema = parse_schema("id int, name string").unwrap();
        let row = GenericRow::new(vec![Value::int(1), Value::Null]);

        let mut encoder = JsonEncoder::new(schema.clone());
        let bytes = encoder.encode(&row).unwrap();
        assert_eq!(bytes, br#"{"id":1}"#);

        let mut encoder = JsonEncoder::new(schema).write_null(true);
        let bytes = encoder.encode(&row).unwrap();
        assert_eq!(bytes, br#"{"id":1,"name":null}"#);
    }

    #[test]
    fn encode_date_timestamp_binary_row() {
        let schema = parse_schema("d date, ts timestamp, raw binary").unwrap();
        let mut encoder = JsonEncoder::new(schema);
        let row = GenericRow::new(vec![Value::int(738887), Value::long(0), Value::binary(vec![1, 2])]);
        let bytes = encoder.encode(&row).unwrap();
        assert_eq!(bytes, br#"{"d":"2024-01-02","raw":[1,2],"ts":"1970-01-01 00:00:00.000000"}"#);
    }

    #[test]
    fn encode_complex_json_row() {
        let schema = parse_schema("tags array<string>, profile struct<age:int,name:string>").unwrap();
        let mut encoder = JsonEncoder::new(schema);
        let row = GenericRow::new(vec![
            Value::array(vec![Value::string("red"), Value::string("blue")]),
            Value::struct_from_values(vec![Value::int(20), Value::string("Alice")]),
        ]);

        let bytes = encoder.encode(&row).unwrap();

        assert_eq!(bytes, br#"{"profile":{"age":20,"name":"Alice"},"tags":["red","blue"]}"#);
    }
}
