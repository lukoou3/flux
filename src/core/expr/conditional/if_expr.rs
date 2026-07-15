use crate::core::DataType;
use crate::core::expr::{Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct If {
    pub predicate: Box<Expr>,
    pub true_value: Box<Expr>,
    pub false_value: Box<Expr>,
}

impl If {
    pub fn new(predicate: Expr, true_value: Expr, false_value: Expr) -> Self {
        Self {
            predicate: Box::new(predicate),
            true_value: Box::new(true_value),
            false_value: Box::new(false_value),
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        if args.len() != 3 {
            return Err(Error::message(format!("if requires 3 arguments, found {}", args.len())));
        }
        let mut args = args.into_iter();
        let predicate = args.next().ok_or_else(|| Error::message("if requires predicate argument"))?;
        let true_value = args.next().ok_or_else(|| Error::message("if requires true value argument"))?;
        let false_value = args
            .next()
            .ok_or_else(|| Error::message("if requires false value argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(predicate, true_value, false_value))))
    }
}

impl ScalarFunction for If {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "if"
    }

    fn data_type(&self) -> &DataType {
        self.true_value.data_type().unwrap_or(&DataType::Null)
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.predicate, &self.true_value, &self.false_value]
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        if args.len() != 3 {
            return Err(Error::message(format!("if requires 3 rewritten arguments, found {}", args.len())));
        }
        let mut args = args.into_iter();
        let predicate = args.next().ok_or_else(|| Error::message("if requires predicate argument"))?;
        let true_value = args.next().ok_or_else(|| Error::message("if requires true value argument"))?;
        let false_value = args
            .next()
            .ok_or_else(|| Error::message("if requires false value argument"))?;
        Ok(Box::new(Self::new(predicate, true_value, false_value)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn check_input_data_types(&self) -> Result<()> {
        match self.predicate.data_type() {
            Some(DataType::Boolean) | None => {}
            Some(data_type) => {
                return Err(Error::message(format!("if predicate requires boolean type, not {data_type}")));
            }
        }

        match (self.true_value.data_type(), self.false_value.data_type()) {
            (Some(left), Some(right)) if left != right => Err(Error::message(format!(
                "if true_value and false_value require same type, not {left} and {right}"
            ))),
            _ => Ok(()),
        }
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::If::new(
            physical_expr::create_physical_expr(&self.predicate)?,
            physical_expr::create_physical_expr(&self.true_value)?,
            physical_expr::create_physical_expr(&self.false_value)?,
        )))
    }
}
