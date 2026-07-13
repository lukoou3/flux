use std::any::Any;
use std::fmt::Debug;

use crate::core::{DataType, Row, Value};
use crate::error::Result;

pub trait PhysicalExpr: Debug + Send + Sync {
    fn as_any(&self) -> &dyn Any;

    fn data_type(&self) -> &DataType;

    fn eval(&self, input: &dyn Row) -> Result<Value>;
}

pub trait UnaryExpr: PhysicalExpr {
    fn child(&self) -> &dyn PhysicalExpr;

    fn eval_unary(&self, input: &dyn Row) -> Result<Value> {
        let value = self.child().eval(input)?;
        if value.is_null() {
            Ok(Value::Null)
        } else {
            self.null_safe_eval(value)
        }
    }

    fn null_safe_eval(&self, value: Value) -> Result<Value>;
}

pub trait BinaryExpr: PhysicalExpr {
    fn left(&self) -> &dyn PhysicalExpr;

    fn right(&self) -> &dyn PhysicalExpr;

    fn eval_binary(&self, input: &dyn Row) -> Result<Value> {
        let left = self.left().eval(input)?;
        if left.is_null() {
            return Ok(Value::Null);
        }

        let right = self.right().eval(input)?;
        if right.is_null() {
            return Ok(Value::Null);
        }

        self.null_safe_eval(left, right)
    }

    fn null_safe_eval(&self, left: Value, right: Value) -> Result<Value>;
}
