use std::any::Any;
use std::cmp::Ordering;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::{Error, Result};

#[derive(Debug)]
pub struct Greatest {
    children: Vec<Box<dyn PhysicalExpr>>,
    data_type: DataType,
}

impl Greatest {
    pub fn new(children: Vec<Box<dyn PhysicalExpr>>) -> Self {
        let data_type = children
            .first()
            .map(|child| child.data_type().clone())
            .unwrap_or(DataType::Null);
        Self { children, data_type }
    }
}

impl PhysicalExpr for Greatest {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        let mut result = Value::Null;
        for child in &mut self.children {
            let value = child.eval(input)?;
            if value.is_null() {
                continue;
            }
            if result.is_null() {
                result = value;
                continue;
            }

            match value.partial_cmp(&result) {
                Some(Ordering::Greater) => result = value,
                Some(_) => {}
                None => {
                    return Err(Error::message(format!("greatest cannot compare values {value:?} and {result:?}")));
                }
            }
        }
        Ok(result)
    }
}
