use crate::core::DataType;
use crate::core::expr::{Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Coalesce {
    pub children: Vec<Expr>,
}

impl Coalesce {
    pub fn new(children: Vec<Expr>) -> Self {
        Self { children }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        if args.is_empty() {
            return Err(Error::message(format!("coalesce requires at least 1 argument, found {}", args.len())));
        }
        Ok(Expr::ScalarFunction(Box::new(Self::new(args))))
    }

    pub fn try_new_nvl(args: Vec<Expr>) -> Result<Expr> {
        if args.len() != 2 {
            return Err(Error::message(format!("nvl requires 2 arguments, found {}", args.len())));
        }
        Ok(Expr::ScalarFunction(Box::new(Self::new(args))))
    }
}

impl ScalarFunction for Coalesce {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "coalesce"
    }

    fn data_type(&self) -> &DataType {
        self.children.first().and_then(Expr::data_type).unwrap_or(&DataType::Null)
    }

    fn args(&self) -> Vec<&Expr> {
        self.children.iter().collect()
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        if args.is_empty() {
            return Err(Error::message(format!(
                "coalesce requires at least 1 rewritten argument, found {}",
                args.len()
            )));
        }
        Ok(Box::new(Self::new(args)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn check_input_data_types(&self) -> Result<()> {
        let Some(data_type) = self.children.first().and_then(Expr::data_type) else {
            return Err(Error::message("coalesce requires at least one argument"));
        };
        if self.children.iter().all(|child| child.data_type() == Some(data_type)) {
            Ok(())
        } else {
            Err(Error::message(format!(
                "coalesce requires all arguments to have the same type: {:?}",
                self.children
            )))
        }
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::Coalesce::new(
            self.children
                .iter()
                .map(physical_expr::create_physical_expr)
                .collect::<Result<Vec<_>>>()?,
        )))
    }
}
