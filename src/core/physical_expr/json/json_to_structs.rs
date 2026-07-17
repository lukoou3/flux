use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Schema, Value};
use crate::error::Result;
use crate::format::Decoder;
use crate::format::json::JsonDecoder;

#[derive(Debug)]
pub struct JsonToStructs {
    json: Box<dyn PhysicalExpr>,
    decoder: JsonDecoder,
    data_type: DataType,
}

impl JsonToStructs {
    pub fn new(json: Box<dyn PhysicalExpr>, schema: Schema) -> Self {
        Self {
            json,
            data_type: DataType::Struct(schema.fields().to_vec()),
            decoder: JsonDecoder::new(schema.clone()),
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

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        let json = self.json.eval(input)?;

        match json {
            Value::String(value) => self
                .decoder
                .decode(value.as_str().as_bytes())
                .map(Value::Struct)
                .or(Ok(Value::Null)),
            Value::Binary(value) => self.decoder.decode(value.as_ref()).map(Value::Struct).or(Ok(Value::Null)),
            _ => Ok(Value::Null),
        }
    }
}
