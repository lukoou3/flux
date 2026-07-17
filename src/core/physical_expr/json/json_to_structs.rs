use std::any::Any;
use std::sync::Mutex;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Schema, Value};
use crate::error::{Error, Result};
use crate::format::Decoder;
use crate::format::json::JsonDecoder;

#[derive(Debug)]
pub struct JsonToStructs {
    json: Box<dyn PhysicalExpr>,
    decoder: Mutex<JsonDecoder>,
    data_type: DataType,
}

impl JsonToStructs {
    pub fn new(json: Box<dyn PhysicalExpr>, schema: Schema) -> Self {
        Self {
            json,
            data_type: DataType::Struct(schema.fields().to_vec()),
            decoder: Mutex::new(JsonDecoder::new(schema.clone())),
        }
    }
}

impl PhysicalExpr for JsonToStructs {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&self, input: &dyn Row) -> Result<Value> {
        let json = self.json.eval(input)?;
        let mut decoder = self
            .decoder
            .lock()
            .map_err(|err| Error::message(format!("json decoder lock poisoned: {err}")))?;

        match json {
            Value::String(value) => decoder
                .decode(value.as_str().as_bytes())
                .map(Value::Struct)
                .or(Ok(Value::Null)),
            Value::Binary(value) => decoder.decode(value.as_ref()).map(Value::Struct).or(Ok(Value::Null)),
            _ => Ok(Value::Null),
        }
    }
}
