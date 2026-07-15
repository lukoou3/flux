use crate::core::DataType;
use crate::core::expr::string::string_types;
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::Result;

#[derive(Clone, Debug)]
pub struct Concat {
    args: Vec<Expr>,
    data_type: DataType,
}

impl Concat {
    pub fn new(args: Vec<Expr>) -> Self {
        Self {
            args,
            data_type: DataType::String,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        Ok(Expr::ScalarFunction(Box::new(Self::new(args))))
    }
}

impl ScalarFunction for Concat {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "concat"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        self.args.iter().collect()
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(string_types(self.args.len()))
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        Ok(Box::new(Self::new(args)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::Concat::new(
            self.args
                .iter()
                .map(physical_expr::create_physical_expr)
                .collect::<Result<Vec<_>>>()?,
        )))
    }
}
