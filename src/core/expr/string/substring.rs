use crate::core::DataType;
use crate::core::expr::string::{expect_arg_range, int_type, string_type};
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Substring {
    str: Box<Expr>,
    pos: Box<Expr>,
    len: Box<Expr>,
    data_type: DataType,
}

impl Substring {
    pub fn new(str: Expr, pos: Expr, len: Expr) -> Self {
        Self {
            str: Box::new(str),
            pos: Box::new(pos),
            len: Box::new(len),
            data_type: DataType::String,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_range("substring", args, 2, 3)?.into_iter();
        let str = args
            .next()
            .ok_or_else(|| Error::message("substring requires string argument"))?;
        let pos = args
            .next()
            .ok_or_else(|| Error::message("substring requires position argument"))?;
        let len = args.next().unwrap_or_else(|| Expr::int_lit(i32::MAX));
        Ok(Expr::ScalarFunction(Box::new(Self::new(str, pos, len))))
    }
}

impl ScalarFunction for Substring {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "substring"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.str, &self.pos, &self.len]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![string_type(), int_type(), int_type()])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count_after_default("substring", args)?.into_iter();
        let str = args
            .next()
            .ok_or_else(|| Error::message("substring requires string argument"))?;
        let pos = args
            .next()
            .ok_or_else(|| Error::message("substring requires position argument"))?;
        let len = args
            .next()
            .ok_or_else(|| Error::message("substring requires length argument"))?;
        Ok(Box::new(Self::new(str, pos, len)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::Substring::new(
            physical_expr::create_physical_expr(&self.str)?,
            physical_expr::create_physical_expr(&self.pos)?,
            physical_expr::create_physical_expr(&self.len)?,
        )))
    }
}

fn expect_arg_count_after_default(name: &str, args: Vec<Expr>) -> Result<Vec<Expr>> {
    if args.len() == 3 {
        Ok(args)
    } else {
        Err(Error::message(format!(
            "{name} requires 3 arguments after default expansion, found {}",
            args.len()
        )))
    }
}
