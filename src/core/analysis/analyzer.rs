use crate::core::analysis::{
    AnalyzerRule, ResolveAliases, ResolveFunctions, ResolveGenerate, ResolveReferences, ResolveRelations, type_coercion_rules,
};
use crate::core::expr::Expr;
use crate::core::logical_plan::{Aggregate, Filter, LogicalPlan};
use crate::core::session::Session;
use crate::core::tree_node::{Transformed, TreeNode};
use crate::error::{Error, Result};

pub struct Analyzer {
    rules: Vec<Box<dyn AnalyzerRule>>,
}

impl Analyzer {
    pub fn new(session: Session) -> Self {
        let mut rules: Vec<Box<dyn AnalyzerRule>> = vec![
            Box::new(ResolveRelations::new(session)),
            Box::new(ResolveReferences),
            Box::new(ResolveGenerate),
            Box::new(ResolveFunctions),
            Box::new(ResolveAliases),
        ];
        rules.extend(type_coercion_rules());
        Self { rules }
    }

    pub fn analyze(&self, plan: LogicalPlan) -> Result<LogicalPlan> {
        let mut plan = plan;
        for _ in 0..10 {
            let mut changed = false;
            for rule in &self.rules {
                let transformed = rule.analyze(plan)?;
                plan = transformed.data;
                changed |= transformed.transformed;
            }
            if !changed {
                break;
            }
        }

        Self::check_analysis(plan)
    }

    fn check_analysis(plan: LogicalPlan) -> Result<LogicalPlan> {
        let plan = plan
            .transform_up(|plan| match plan {
                LogicalPlan::UnresolvedRelation(name) => Err(Error::message(format!("table or view not found: {name}"))),
                plan => plan.map_expressions(|expr| {
                    expr.transform_up(|expr| match expr {
                        Expr::UnresolvedAttribute(parts) => {
                            Err(Error::message(format!("cannot resolve column '{}'", parts.join("."))))
                        }
                        Expr::UnresolvedStar(parts) if parts.is_empty() => Err(Error::message("cannot resolve '*'")),
                        Expr::UnresolvedStar(parts) => Err(Error::message(format!("cannot resolve '{}.*'", parts.join(".")))),
                        Expr::UnresolvedAlias(child) => {
                            Err(Error::message(format!("cannot resolve alias for '{}'", child.sql())))
                        }
                        Expr::UnresolvedExtractValue(_) => Err(Error::message(format!("cannot resolve expression {expr:?}"))),
                        Expr::UnresolvedFunction(function) => {
                            Err(Error::message(format!("cannot resolve function '{}'", function.name)))
                        }
                        Expr::UnresolvedGenerator(generator) => {
                            Err(Error::message(format!("cannot resolve generator '{}'", generator.name)))
                        }
                        expr => {
                            expr.check_input_data_types().map_err(|err| {
                                Error::message(format!("cannot resolve {} due to data type mismatch: {err}", expr.sql()))
                            })?;
                            Ok(Transformed::no(expr))
                        }
                    })
                }),
            })?
            .data;

        let plan = plan
            .transform_up(|plan| match plan {
                LogicalPlan::Filter(Filter { condition, child: _ })
                    if condition.data_type() != Some(&crate::core::DataType::Boolean) =>
                {
                    Err(Error::message(format!(
                        "filter expression '{}' of type {} is not boolean",
                        condition.sql(),
                        condition
                            .data_type()
                            .map(ToString::to_string)
                            .unwrap_or_else(|| "unknown".to_string())
                    )))
                }
                LogicalPlan::Aggregate(aggregate) => {
                    Self::check_aggregate(&aggregate)?;
                    Ok(Transformed::no(LogicalPlan::Aggregate(aggregate)))
                }
                plan if !plan.resolved() => Err(Error::message(format!("unresolved operator {plan:?}"))),
                plan => Ok(Transformed::no(plan)),
            })?
            .data;

        Ok(plan)
    }

    fn check_aggregate(_aggregate: &Aggregate) -> Result<()> {
        Ok(())
    }
}
