use crate::core::expr::math::{boolean_type, expect_arg_range, int_or_long_type};
use crate::core::expr::{ExpectedInputType, Expr, Literal, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::core::{DataType, Value};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Bin {
    child: Box<Expr>,
    padding: Box<Expr>,
    data_type: DataType,
}

impl Bin {
    pub fn new(child: Expr, padding: Expr) -> Self {
        Self {
            child: Box::new(child),
            padding: Box::new(padding),
            data_type: DataType::String,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_range("bin", args, 1, 2)?.into_iter();
        let child = args.next().ok_or_else(|| Error::message("bin requires child argument"))?;
        let padding = args.next().unwrap_or_else(|| Expr::boolean_lit(false));
        Ok(Expr::ScalarFunction(Box::new(Self::new(child, padding))))
    }
}

impl ScalarFunction for Bin {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "bin"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.child, &self.padding]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![int_or_long_type(), boolean_type()])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count_after_default("bin", args)?.into_iter();
        let child = args.next().ok_or_else(|| Error::message("bin requires child argument"))?;
        let padding = args.next().ok_or_else(|| Error::message("bin requires padding argument"))?;
        Ok(Box::new(Self::new(child, padding)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        let padding = match self.padding.as_ref() {
            Expr::Literal(Literal {
                value: Value::Boolean(value),
                data_type: DataType::Boolean,
            }) => *value,
            expr => {
                return Err(Error::message(format!(
                    "bin requires padding argument to be boolean literal, found {}",
                    expr.sql()
                )));
            }
        };
        Ok(Box::new(physical_expr::Bin::new(
            physical_expr::create_physical_expr(&self.child)?,
            padding,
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
