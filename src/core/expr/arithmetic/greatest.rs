use crate::core::DataType;
use crate::core::expr::arithmetic::expect_at_least;
use crate::core::expr::{Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Greatest {
    pub children: Vec<Expr>,
    data_type: DataType,
}

impl Greatest {
    pub fn new(children: Vec<Expr>) -> Self {
        let data_type = children.first().and_then(Expr::data_type).cloned().unwrap_or(DataType::Null);
        Self { children, data_type }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        Ok(Expr::ScalarFunction(Box::new(Self::new(expect_at_least("greatest", args, 2)?))))
    }
}

impl ScalarFunction for Greatest {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "greatest"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        self.children.iter().collect()
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        Ok(Box::new(Self::new(expect_at_least("greatest", args, 2)?)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn check_input_data_types(&self) -> Result<()> {
        let Some(data_type) = self.children.first().and_then(Expr::data_type) else {
            return Ok(());
        };
        if !data_type.is_orderable() {
            return Err(Error::message(format!("greatest requires orderable type, not {data_type}")));
        }
        for child in &self.children[1..] {
            if let Some(child_type) = child.data_type()
                && child_type != data_type
            {
                return Err(Error::message(format!(
                    "greatest requires all arguments to have same type, not {data_type} and {child_type}"
                )));
            }
        }
        Ok(())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::Greatest::new(
            self.children
                .iter()
                .map(physical_expr::create_physical_expr)
                .collect::<Result<Vec<_>>>()?,
        )))
    }
}
