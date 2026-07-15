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

pub trait TernaryExpr: PhysicalExpr {
    fn child1(&self) -> &dyn PhysicalExpr;

    fn child2(&self) -> &dyn PhysicalExpr;

    fn child3(&self) -> &dyn PhysicalExpr;

    fn eval_ternary(&self, input: &dyn Row) -> Result<Value> {
        let value1 = self.child1().eval(input)?;
        if value1.is_null() {
            return Ok(Value::Null);
        }

        let value2 = self.child2().eval(input)?;
        if value2.is_null() {
            return Ok(Value::Null);
        }

        let value3 = self.child3().eval(input)?;
        if value3.is_null() {
            return Ok(Value::Null);
        }

        self.null_safe_eval(value1, value2, value3)
    }

    fn null_safe_eval(&self, value1: Value, value2: Value, value3: Value) -> Result<Value>;
}
