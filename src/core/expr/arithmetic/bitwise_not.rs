use crate::core::DataType;
use crate::core::expr::arithmetic::expect_arg_count;
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct BitwiseNot {
    child: Box<Expr>,
    data_type: DataType,
}

impl BitwiseNot {
    pub fn new(child: Expr) -> Self {
        let data_type = child.data_type().cloned().unwrap_or(DataType::Null);
        Self {
            child: Box::new(child),
            data_type,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_count("bit_not", args, 1)?.into_iter();
        let child = args.next().ok_or_else(|| Error::message("bit_not requires child argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(child))))
    }
}

impl ScalarFunction for BitwiseNot {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "bit_not"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.child]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![ExpectedInputType::Integral])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count("bit_not", args, 1)?.into_iter();
        let child = args.next().ok_or_else(|| Error::message("bit_not requires child argument"))?;
        Ok(Box::new(Self::new(child)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::BitwiseNot::new(physical_expr::create_physical_expr(
            &self.child,
        )?)))
    }

    fn sql(&self) -> String {
        format!("~{}", self.child.sql())
    }
}
