use crate::core::DataType;
use crate::core::expr::string::{expect_arg_count, string_type};
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Lower {
    child: Box<Expr>,
    data_type: DataType,
}

impl Lower {
    pub fn new(child: Expr) -> Self {
        Self {
            child: Box::new(child),
            data_type: DataType::String,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_count("lower", args, 1)?.into_iter();
        let child = args.next().ok_or_else(|| Error::message("lower requires 1 argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(child))))
    }
}

impl ScalarFunction for Lower {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "lower"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.child]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![string_type()])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count("lower", args, 1)?.into_iter();
        let child = args.next().ok_or_else(|| Error::message("lower requires 1 argument"))?;
        Ok(Box::new(Self::new(child)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::Lower::new(physical_expr::create_physical_expr(&self.child)?)))
    }
}
