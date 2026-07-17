use std::any::Any;
use std::fmt::Debug;

use crate::core::{DataType, Row, Value};
use crate::error::Result;

pub trait PhysicalExpr: Debug {
    fn as_any(&self) -> &dyn Any;

    fn data_type(&self) -> &DataType;

    fn eval(&mut self, input: &dyn Row) -> Result<Value>;
}

pub trait UnaryExpr: PhysicalExpr {
    fn child(&mut self) -> &mut dyn PhysicalExpr;

    fn eval_unary(&mut self, input: &dyn Row) -> Result<Value> {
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
    fn left(&mut self) -> &mut dyn PhysicalExpr;

    fn right(&mut self) -> &mut dyn PhysicalExpr;

    fn eval_binary(&mut self, input: &dyn Row) -> Result<Value> {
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
    fn child1(&mut self) -> &mut dyn PhysicalExpr;

    fn child2(&mut self) -> &mut dyn PhysicalExpr;

    fn child3(&mut self) -> &mut dyn PhysicalExpr;

    fn eval_ternary(&mut self, input: &dyn Row) -> Result<Value> {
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
