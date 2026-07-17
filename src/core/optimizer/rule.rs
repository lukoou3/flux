use std::collections::HashSet;
use std::fmt::Debug;

use crate::core::expr::{Cast, Expr, If, In, InSet, Literal};
use crate::core::logical_plan::{LogicalPlan, SubqueryAlias};
use crate::core::physical_expr::create_physical_expr;
use crate::core::tree_node::{Transformed, TreeNode};
use crate::core::{DataType, GenericRow, Value};
use crate::error::{Error, Result};

pub trait OptimizerRule: Debug {
    fn optimize(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>>;

    fn name(&self) -> &str;
}

#[derive(Debug)]
pub struct ConstantFolding;

impl OptimizerRule for ConstantFolding {
    fn optimize(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            expr @ Expr::Literal(_) => Ok(Transformed::no(expr)),
            expr if expr.foldable() => {
                let mut physical = create_physical_expr(&expr)?;
                let value = physical.eval(&GenericRow::new(Vec::new()))?;
                Ok(Transformed::yes(Expr::lit(value, physical.data_type().clone())))
            }
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "ConstantFolding"
    }
}

#[derive(Debug)]
pub struct SimplifyCasts;

impl OptimizerRule for SimplifyCasts {
    fn optimize(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            Expr::Cast(Cast { child, data_type }) if child.data_type() == Some(&data_type) => Ok(Transformed::yes(*child)),
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "SimplifyCasts"
    }
}

#[derive(Debug)]
pub struct OptimizeIn;

impl OptimizerRule for OptimizeIn {
    fn optimize(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            Expr::In(In { value, list }) if list.is_empty() => {
                let expr = Expr::ScalarFunction(Box::new(If::new(
                    (*value).is_not_null(),
                    Expr::boolean_lit(false),
                    Expr::Literal(Literal::new(Value::Null, DataType::Boolean)),
                )));
                Ok(Transformed::yes(expr))
            }
            Expr::In(In { value, list }) if list.iter().all(is_literal) => optimize_literal_in(value, list),
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "OptimizeIn"
    }
}

fn optimize_literal_in(value: Box<Expr>, list: Vec<Expr>) -> Result<Transformed<Expr>> {
    let data_type = value
        .data_type()
        .cloned()
        .ok_or_else(|| Error::message(format!("cannot infer type for {}", value.sql())))?;
    let values = list.iter().map(literal_value).collect::<Result<HashSet<_>>>()?;
    let new_list = values
        .into_iter()
        .map(|value| Expr::lit(value, data_type.clone()))
        .collect::<Vec<_>>();

    if new_list.len() == 1 {
        let Some(only) = new_list.into_iter().next() else {
            return Err(Error::message("in list rewrite produced no expression"));
        };
        Ok(Transformed::yes((*value).eq(only)))
    } else if new_list.len() > 10 {
        Ok(Transformed::yes(Expr::ScalarFunction(Box::new(InSet::new(value, new_list)))))
    } else if new_list.len() < list.len() {
        Ok(Transformed::yes(Expr::In(In::new(value, new_list))))
    } else {
        Ok(Transformed::no(Expr::In(In::new(value, list))))
    }
}

fn is_literal(expr: &Expr) -> bool {
    matches!(expr, Expr::Literal(_))
}

fn literal_value(expr: &Expr) -> Result<Value> {
    match expr {
        Expr::Literal(Literal { value, .. }) => Ok(value.clone()),
        expr => Err(Error::message(format!("expected literal expression, got {}", expr.sql()))),
    }
}

#[derive(Debug)]
pub struct EliminateSubqueryAliases;

impl OptimizerRule for EliminateSubqueryAliases {
    fn optimize(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up(|plan| match plan {
            LogicalPlan::SubqueryAlias(SubqueryAlias { child, .. }) => Ok(Transformed::yes((*child).clone())),
            plan => Ok(Transformed::no(plan)),
        })
    }

    fn name(&self) -> &str {
        "EliminateSubqueryAliases"
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::core::expr::{BinaryOperator, Operator};
    use crate::core::logical_plan::{Expression, LogicalPlan};
    use crate::core::optimizer::Optimizer;
    use crate::core::physical_expr::create_physical_expr;

    use super::*;

    #[test]
    fn optimize_in_rewrites_single_literal_to_equal() {
        let plan = expression_plan(Expr::col(0, DataType::Int).in_list(vec![Expr::int_lit(1)]));
        let optimized = Optimizer::new().optimize(plan).unwrap();
        let LogicalPlan::Expression(Expression { expr, .. }) = optimized else {
            panic!("expected expression plan");
        };
        assert!(matches!(expr, Expr::BinaryOperator(BinaryOperator { op: Operator::Eq, .. })));
    }

    #[test]
    fn optimize_in_keeps_small_literal_list_as_in() {
        let plan = expression_plan(Expr::col(0, DataType::Int).in_list(vec![Expr::int_lit(1), Expr::int_lit(2)]));
        let optimized = Optimizer::new().optimize(plan).unwrap();
        let LogicalPlan::Expression(Expression { expr, .. }) = optimized else {
            panic!("expected expression plan");
        };
        assert!(matches!(expr, Expr::In(_)));
    }

    #[test]
    fn optimize_in_rewrites_large_literal_list_to_in_set() {
        let list = (0..11).map(Expr::int_lit).collect::<Vec<_>>();
        let plan = expression_plan(Expr::col(0, DataType::Int).in_list(list));
        let optimized = Optimizer::new().optimize(plan).unwrap();
        let LogicalPlan::Expression(Expression { expr, .. }) = optimized else {
            panic!("expected expression plan");
        };
        assert!(matches!(&expr, Expr::ScalarFunction(function) if function.as_any().is::<InSet>()));
        let mut physical = create_physical_expr(&expr).unwrap();
        assert_eq!(physical.eval(&GenericRow::new(vec![Value::int(7)])).unwrap(), Value::boolean(true));
        assert_eq!(physical.eval(&GenericRow::new(vec![Value::int(20)])).unwrap(), Value::boolean(false));
    }

    #[test]
    fn optimize_in_deduplicates_literal_list() {
        let plan =
            expression_plan(Expr::col(0, DataType::Int).in_list(vec![Expr::int_lit(1), Expr::int_lit(1), Expr::int_lit(2)]));
        let optimized = Optimizer::new().optimize(plan).unwrap();
        let LogicalPlan::Expression(Expression { expr, .. }) = optimized else {
            panic!("expected expression plan");
        };
        let Expr::In(In { list, .. }) = expr else {
            panic!("expected in expression");
        };
        assert_eq!(list.len(), 2);
    }

    fn expression_plan(expr: Expr) -> LogicalPlan {
        LogicalPlan::Expression(Expression::new(expr, Arc::new(LogicalPlan::OneRowRelation)))
    }
}
