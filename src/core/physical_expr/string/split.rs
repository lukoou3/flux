use std::any::Any;

use crate::core::physical_expr::{BinaryExpr, PhysicalExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct StringSplit {
    str: Box<dyn PhysicalExpr>,
    delimiter: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl StringSplit {
    pub fn new(str: Box<dyn PhysicalExpr>, delimiter: Box<dyn PhysicalExpr>) -> Self {
        Self {
            str,
            delimiter,
            data_type: DataType::Array(Box::new(DataType::String)),
        }
    }
}

impl BinaryExpr for StringSplit {
    fn left(&mut self) -> &mut dyn PhysicalExpr {
        self.str.as_mut()
    }

    fn right(&mut self) -> &mut dyn PhysicalExpr {
        self.delimiter.as_mut()
    }

    fn null_safe_eval(&self, str: Value, delimiter: Value) -> Result<Value> {
        let str = str.get_string()?;
        let delimiter = delimiter.get_string()?;
        Ok(Value::array(str.split(delimiter).map(Value::string).collect::<Vec<_>>()))
    }
}

impl PhysicalExpr for StringSplit {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        self.eval_binary(input)
    }
}
