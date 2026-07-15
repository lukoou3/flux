use itertools::Itertools;

use crate::core::DataType;
use crate::core::expr::{Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct CaseWhen {
    pub branches: Vec<(Expr, Expr)>,
    pub else_value: Box<Expr>,
}

impl CaseWhen {
    pub fn new(branches: Vec<(Expr, Expr)>, else_value: Expr) -> Self {
        Self {
            branches,
            else_value: Box::new(else_value),
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut branches = Vec::new();
        for index in (0..args.len()).step_by(2) {
            if index + 1 >= args.len() {
                break;
            }
            branches.push((args[index].clone(), args[index + 1].clone()));
        }
        let else_value = if args.len() % 2 == 1 {
            args[args.len() - 1].clone()
        } else {
            Expr::null_lit()
        };
        Ok(Expr::ScalarFunction(Box::new(Self::new(branches, else_value))))
    }
}

impl ScalarFunction for CaseWhen {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "case_when"
    }

    fn data_type(&self) -> &DataType {
        self.else_value.data_type().unwrap_or(&DataType::Null)
    }

    fn args(&self) -> Vec<&Expr> {
        let mut args = Vec::with_capacity(self.branches.len() * 2 + 1);
        for (condition, value) in &self.branches {
            args.push(condition);
            args.push(value);
        }
        args.push(&self.else_value);
        args
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        if args.len() != self.branches.len() * 2 + 1 {
            return Err(Error::message(format!(
                "case_when requires {} rewritten arguments, found {}",
                self.branches.len() * 2 + 1,
                args.len()
            )));
        }
        let mut branches = Vec::with_capacity(self.branches.len());
        for index in (0..self.branches.len() * 2).step_by(2) {
            branches.push((args[index].clone(), args[index + 1].clone()));
        }
        let else_value = args
            .last()
            .cloned()
            .ok_or_else(|| Error::message("case_when requires else value argument"))?;
        Ok(Box::new(Self::new(branches, else_value)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn check_input_data_types(&self) -> Result<()> {
        let Some(output_type) = self.else_value.data_type() else {
            return Ok(());
        };

        for (condition, value) in &self.branches {
            match condition.data_type() {
                Some(DataType::Boolean) | None => {}
                Some(data_type) => {
                    return Err(Error::message(format!("case_when condition requires boolean type, not {data_type}")));
                }
            }
            if let Some(value_type) = value.data_type() {
                if value_type != output_type {
                    return Err(Error::message(format!(
                        "case_when branch values require same type, not {value_type} and {output_type}"
                    )));
                }
            }
        }
        Ok(())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        let branches = self
            .branches
            .iter()
            .map(|(condition, value)| {
                Ok((
                    physical_expr::create_physical_expr(condition)?,
                    physical_expr::create_physical_expr(value)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Box::new(physical_expr::CaseWhen::new(
            branches,
            physical_expr::create_physical_expr(&self.else_value)?,
        )))
    }

    fn sql(&self) -> String {
        let cases = self
            .branches
            .iter()
            .map(|(condition, value)| format!(" when {} then {}", condition.sql(), value.sql()))
            .join("");
        format!("case{} else {} end", cases, self.else_value.sql())
    }
}
