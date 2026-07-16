use std::collections::HashSet;

use crate::core::DataType;
use crate::core::expr::{Expr, Literal, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct InSet {
    pub child: Box<Expr>,
    pub hset: Vec<Expr>,
}

impl InSet {
    pub fn new(child: Box<Expr>, hset: Vec<Expr>) -> Self {
        Self { child, hset }
    }
}

impl ScalarFunction for InSet {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "in_set"
    }

    fn data_type(&self) -> &DataType {
        &DataType::Boolean
    }

    fn args(&self) -> Vec<&Expr> {
        std::iter::once(self.child.as_ref()).chain(self.hset.iter()).collect()
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        if args.len() < 2 {
            return Err(Error::message(format!("in_set requires at least 2 arguments, found {}", args.len())));
        }
        let mut args = args.into_iter();
        let child = args.next().ok_or_else(|| Error::message("in_set requires child argument"))?;
        Ok(Box::new(Self::new(Box::new(child), args.collect())))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        let child = physical_expr::create_physical_expr(&self.child)?;
        let mut set = HashSet::new();
        for expr in &self.hset {
            match expr {
                Expr::Literal(Literal { value, .. }) => {
                    set.insert(value.clone());
                }
                expr => {
                    return Err(Error::message(format!("in_set only supports literal set arguments, got {}", expr.sql())));
                }
            }
        }
        Ok(Box::new(physical_expr::InSet::new(child, set)))
    }
}
