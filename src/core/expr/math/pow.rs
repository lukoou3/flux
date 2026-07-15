use crate::core::DataType;
use crate::core::expr::math::{double_type, expect_arg_count};
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Pow {
    left: Box<Expr>,
    right: Box<Expr>,
    data_type: DataType,
}

impl Pow {
    pub fn new(left: Expr, right: Expr) -> Self {
        Self {
            left: Box::new(left),
            right: Box::new(right),
            data_type: DataType::Double,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_count("pow", args, 2)?.into_iter();
        let left = args.next().ok_or_else(|| Error::message("pow requires left argument"))?;
        let right = args.next().ok_or_else(|| Error::message("pow requires right argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(left, right))))
    }
}

impl ScalarFunction for Pow {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "pow"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.left, &self.right]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![double_type(), double_type()])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count("pow", args, 2)?.into_iter();
        let left = args.next().ok_or_else(|| Error::message("pow requires left argument"))?;
        let right = args.next().ok_or_else(|| Error::message("pow requires right argument"))?;
        Ok(Box::new(Self::new(left, right)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::Pow::new(
            physical_expr::create_physical_expr(&self.left)?,
            physical_expr::create_physical_expr(&self.right)?,
        )))
    }
}
