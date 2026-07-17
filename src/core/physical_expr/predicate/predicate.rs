use crate::core::expr::Expr;
use crate::core::physical_expr::{PhysicalExpr, create_physical_expr};
use crate::core::{Row, Value};
use crate::error::{Error, Result};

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

    pub fn eval(&mut self, input: &dyn Row) -> Result<bool> {
        match self.expr.eval(input)? {
            Value::Boolean(value) => Ok(value),
            Value::Null => Ok(false),
            value => Err(Error::message(format!("predicate expects boolean expression, got {value:?}"))),
        }
    }
}
