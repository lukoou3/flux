use std::any::Any;

use crate::core::physical_expr::{BinaryExpr, PhysicalExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Round {
    child: Box<dyn PhysicalExpr>,
    scale: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl Round {
    pub fn new(child: Box<dyn PhysicalExpr>, scale: Box<dyn PhysicalExpr>) -> Self {
        Self {
            child,
            scale,
            data_type: DataType::Double,
        }
    }
}

impl BinaryExpr for Round {
    fn left(&mut self) -> &mut dyn PhysicalExpr {
        self.child.as_mut()
    }

    fn right(&mut self) -> &mut dyn PhysicalExpr {
        self.scale.as_mut()
    }

    fn null_safe_eval(&self, child: Value, scale: Value) -> Result<Value> {
        let factor = 10.0_f64.powi(scale.get_int()?);
        Ok(Value::Double((child.get_double()? * factor).round() / factor))
    }
}

impl PhysicalExpr for Round {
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
