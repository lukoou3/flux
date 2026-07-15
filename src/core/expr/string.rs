use crate::core::DataType;
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Length {
    child: Box<Expr>,
    data_type: DataType,
}

impl Length {
    pub fn new(child: Expr) -> Self {
        Self {
            child: Box::new(child),
            data_type: DataType::Int,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        if args.len() != 1 {
            return Err(Error::message(format!("length requires 1 argument, found {}", args.len())));
        }
        let mut args = args.into_iter();
        let child = args.next().ok_or_else(|| Error::message("length requires 1 argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(child))))
    }
}

impl ScalarFunction for Length {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "length"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.child]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![ExpectedInputType::AnyOf(vec![
            ExpectedInputType::Type(DataType::String),
            ExpectedInputType::Type(DataType::Binary),
        ])])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        if args.len() != 1 {
            return Err(Error::message(format!("length requires 1 argument, found {}", args.len())));
        }
        let mut args = args.into_iter();
        let child = args.next().ok_or_else(|| Error::message("length requires 1 argument"))?;
        Ok(Box::new(Self::new(child)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::Length::new(physical_expr::create_physical_expr(&self.child)?)))
    }
}
