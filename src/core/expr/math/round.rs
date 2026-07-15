use crate::core::DataType;
use crate::core::expr::math::{double_type, expect_arg_range, int_type};
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Round {
    child: Box<Expr>,
    scale: Box<Expr>,
    data_type: DataType,
}

impl Round {
    pub fn new(child: Expr, scale: Expr) -> Self {
        Self {
            child: Box::new(child),
            scale: Box::new(scale),
            data_type: DataType::Double,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_range("round", args, 1, 2)?.into_iter();
        let child = args.next().ok_or_else(|| Error::message("round requires child argument"))?;
        let scale = args.next().unwrap_or_else(|| Expr::int_lit(0));
        Ok(Expr::ScalarFunction(Box::new(Self::new(child, scale))))
    }
}

impl ScalarFunction for Round {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "round"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.child, &self.scale]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![double_type(), int_type()])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count_after_default("round", args)?.into_iter();
        let child = args.next().ok_or_else(|| Error::message("round requires child argument"))?;
        let scale = args.next().ok_or_else(|| Error::message("round requires scale argument"))?;
        Ok(Box::new(Self::new(child, scale)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::Round::new(
            physical_expr::create_physical_expr(&self.child)?,
            physical_expr::create_physical_expr(&self.scale)?,
        )))
    }
}

fn expect_arg_count_after_default(name: &str, args: Vec<Expr>) -> Result<Vec<Expr>> {
    if args.len() == 2 {
        Ok(args)
    } else {
        Err(Error::message(format!(
            "{name} requires 2 arguments after default expansion, found {}",
            args.len()
        )))
    }
}
