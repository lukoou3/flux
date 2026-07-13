use std::any::Any;

use crate::core::expr::Expr;
use crate::core::physical_expr::{PhysicalExpr, create_physical_expr};
use crate::core::{DataType, Row, Value};
use crate::error::{Error, Result};

#[derive(Debug)]
pub struct Not {
    child: Box<dyn PhysicalExpr>,
}

impl Not {
    pub fn new(child: Box<dyn PhysicalExpr>) -> Self {
        Self { child }
    }
}

impl PhysicalExpr for Not {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &DataType::Boolean
    }

    fn eval(&self, input: &dyn Row) -> Result<Value> {
        match self.child.eval(input)? {
            Value::Null => Ok(Value::Null),
            Value::Boolean(value) => Ok(Value::Boolean(!value)),
            value => Err(Error::message(format!("NOT expects boolean, got {value:?}"))),
        }
    }
}

#[derive(Debug)]
pub struct In {
    value: Box<dyn PhysicalExpr>,
    list: Vec<Box<dyn PhysicalExpr>>,
}

impl In {
    pub fn new(value: Box<dyn PhysicalExpr>, list: Vec<Box<dyn PhysicalExpr>>) -> Self {
        Self { value, list }
    }
}

impl PhysicalExpr for In {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &DataType::Boolean
    }

    fn eval(&self, input: &dyn Row) -> Result<Value> {
        let value = self.value.eval(input)?;
        if value.is_null() {
            return Ok(Value::Null);
        }

        let mut has_null = false;
        for item in &self.list {
            let item = item.eval(input)?;
            if item.is_null() {
                has_null = true;
            } else if item == value {
                return Ok(Value::Boolean(true));
            }
        }

        Ok(if has_null { Value::Null } else { Value::Boolean(false) })
    }
}

#[derive(Debug)]
pub struct Predicate {
    expr: Box<dyn PhysicalExpr>,
}

impl Predicate {
    pub fn new(expr: Box<dyn PhysicalExpr>) -> Self {
        Self { expr }
    }

    pub fn from_expr(expr: &Expr) -> Result<Self> {
        Ok(Self::new(create_physical_expr(expr)?))
    }

    pub fn eval(&self, input: &dyn Row) -> Result<bool> {
        match self.expr.eval(input)? {
            Value::Boolean(value) => Ok(value),
            Value::Null => Ok(false),
            value => Err(Error::message(format!("predicate expects boolean expression, got {value:?}"))),
        }
    }
}
