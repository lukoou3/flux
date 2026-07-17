use std::any::Any;

use crate::core::physical_expr::{PhysicalExpr, TernaryExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct SplitPart {
    str: Box<dyn PhysicalExpr>,
    delimiter: Box<dyn PhysicalExpr>,
    part: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl SplitPart {
    pub fn new(str: Box<dyn PhysicalExpr>, delimiter: Box<dyn PhysicalExpr>, part: Box<dyn PhysicalExpr>) -> Self {
        Self {
            str,
            delimiter,
            part,
            data_type: DataType::String,
        }
    }
}

impl TernaryExpr for SplitPart {
    fn child1(&mut self) -> &mut dyn PhysicalExpr {
        self.str.as_mut()
    }

    fn child2(&mut self) -> &mut dyn PhysicalExpr {
        self.delimiter.as_mut()
    }

    fn child3(&mut self) -> &mut dyn PhysicalExpr {
        self.part.as_mut()
    }

    fn null_safe_eval(&self, str: Value, delimiter: Value, part: Value) -> Result<Value> {
        let str = str.get_string()?;
        let delimiter = delimiter.get_string()?;
        let part = part.get_int()?;
        let parts = str.split(delimiter).collect::<Vec<_>>();
        let len = parts.len();

        let index = match part.cmp(&0) {
            std::cmp::Ordering::Less => len as i32 + part,
            std::cmp::Ordering::Equal => return Ok(Value::Null),
            std::cmp::Ordering::Greater => part - 1,
        };

        if index >= 0 && (index as usize) < len {
            Ok(Value::string(parts[index as usize]))
        } else {
            Ok(Value::string(""))
        }
    }
}

impl PhysicalExpr for SplitPart {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        self.eval_ternary(input)
    }
}
