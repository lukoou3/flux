use serde_json::Value as JsonValue;

use crate::core::{DataType, Row, Schema, Value};
use crate::error::{Error, Result};
use crate::format::Encoder;

pub struct JsonEncoder {
    schema: Schema,
    buffer: Vec<u8>,
}

impl JsonEncoder {
    pub fn new(schema: Schema) -> Self {
        Self {
            schema,
            buffer: Vec::new(),
        }
    }

    fn encode_value(&self, index: usize, value: &Value) -> Result<JsonValue> {
        if value.is_null() {
            return Ok(JsonValue::Null);
        }

        let field = self.schema.field(index);
        match (&field.data_type, value) {
            (DataType::Int, Value::Int(value)) => Ok(JsonValue::from(*value)),
            (DataType::Long, Value::Long(value)) => Ok(JsonValue::from(*value)),
            (DataType::Float, Value::Float(value)) => Ok(JsonValue::from(*value)),
            (DataType::Double, Value::Double(value)) => Ok(JsonValue::from(*value)),
            (DataType::Boolean, Value::Boolean(value)) => Ok(JsonValue::from(*value)),
            (DataType::String, Value::String(value)) => Ok(JsonValue::from(value.as_str())),
            _ => Err(Error::message(format!(
                "field '{}' expects {}, got {value:?}",
                field.name, field.data_type
            ))),
        }
    }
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
            object.insert(field.name.clone(), self.encode_value(index, row.get(index))?);
        }

        self.buffer.clear();
        serde_json::to_writer(&mut self.buffer, &JsonValue::Object(object))?;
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
}
