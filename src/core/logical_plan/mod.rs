use std::sync::Arc;

use crate::core::DataType;
use crate::core::expr::{Alias, AttributeReference, Expr};
use crate::core::tree_node::{Transformed, TreeNode, TreeNodeContainer, TreeNodeRecursion};
use crate::error::{Error, Result};

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum LogicalPlan {
    UnresolvedRelation(String),
    OneRowRelation,
    RelationPlaceholder(RelationPlaceholder),
    Project(Project),
    Filter(Filter),
    SubqueryAlias(SubqueryAlias),
    Expression(Expression),
    Aggregate(Aggregate),
}

impl LogicalPlan {
    pub fn children(&self) -> Vec<&LogicalPlan> {
        match self {
            LogicalPlan::UnresolvedRelation(_) | LogicalPlan::OneRowRelation | LogicalPlan::RelationPlaceholder(_) => Vec::new(),
            LogicalPlan::Project(Project { child, .. })
            | LogicalPlan::Filter(Filter { child, .. })
            | LogicalPlan::SubqueryAlias(SubqueryAlias { child, .. })
            | LogicalPlan::Expression(Expression { child, .. })
            | LogicalPlan::Aggregate(Aggregate { child, .. }) => vec![child.as_ref()],
        }
    }

    pub fn expressions(&self) -> Vec<&Expr> {
        match self {
            LogicalPlan::UnresolvedRelation(_)
            | LogicalPlan::OneRowRelation
            | LogicalPlan::RelationPlaceholder(_)
            | LogicalPlan::SubqueryAlias(_) => Vec::new(),
            LogicalPlan::Project(Project { project_list, .. }) => project_list.iter().collect(),
            LogicalPlan::Filter(Filter { condition, .. }) => vec![condition],
            LogicalPlan::Expression(Expression { expr, .. }) => vec![expr],
            LogicalPlan::Aggregate(Aggregate {
                grouping_exprs,
                aggregate_exprs,
                ..
            }) => grouping_exprs.iter().chain(aggregate_exprs).collect(),
        }
    }

    pub fn resolved(&self) -> bool {
        match self {
            LogicalPlan::UnresolvedRelation(_) => false,
            _ => self.expressions().iter().all(|expr| expr.resolved()) && self.children_resolved(),
        }
    }

    pub fn children_resolved(&self) -> bool {
        self.children().iter().all(|child| child.resolved())
    }

    pub fn output(&self) -> Result<Vec<AttributeReference>> {
        match self {
            LogicalPlan::UnresolvedRelation(_) | LogicalPlan::OneRowRelation => Ok(Vec::new()),
            LogicalPlan::RelationPlaceholder(RelationPlaceholder { output, .. }) => Ok(output.clone()),
            LogicalPlan::Project(Project { project_list, .. }) => {
                project_list.iter().map(project_expr_to_attribute).collect::<Result<Vec<_>>>()
            }
            LogicalPlan::Filter(Filter { child, .. }) => child.output(),
            LogicalPlan::SubqueryAlias(alias) => alias.output(),
            LogicalPlan::Expression(Expression { expr, .. }) => Ok(vec![project_expr_to_attribute(expr)?]),
            LogicalPlan::Aggregate(Aggregate { aggregate_exprs, .. }) => aggregate_exprs
                .iter()
                .map(project_expr_to_attribute)
                .collect::<Result<Vec<_>>>(),
        }
    }

    pub fn child_attributes(&self) -> Result<Vec<AttributeReference>> {
        self.children()
            .into_iter()
            .map(LogicalPlan::output)
            .collect::<Result<Vec<_>>>()
            .map(|outputs| outputs.into_iter().flatten().collect())
    }

    pub fn map_expressions<F: FnMut(Expr) -> Result<Transformed<Expr>>>(self, mut f: F) -> Result<Transformed<Self>> {
        Ok(match self {
            LogicalPlan::UnresolvedRelation(_)
            | LogicalPlan::OneRowRelation
            | LogicalPlan::RelationPlaceholder(_)
            | LogicalPlan::SubqueryAlias(_) => Transformed::no(self),
            LogicalPlan::Project(Project { project_list, child }) => project_list
                .map_elements(f)?
                .update_data(|project_list| LogicalPlan::Project(Project { project_list, child })),
            LogicalPlan::Filter(Filter { condition, child }) => {
                f(condition)?.update_data(|condition| LogicalPlan::Filter(Filter { condition, child }))
            }
            LogicalPlan::Expression(Expression { expr, child }) => {
                f(expr)?.update_data(|expr| LogicalPlan::Expression(Expression { expr, child }))
            }
            LogicalPlan::Aggregate(Aggregate {
                grouping_exprs,
                aggregate_exprs,
                child,
            }) => (grouping_exprs, aggregate_exprs)
                .map_elements(f)?
                .update_data(|(grouping_exprs, aggregate_exprs)| {
                    LogicalPlan::Aggregate(Aggregate {
                        grouping_exprs,
                        aggregate_exprs,
                        child,
                    })
                }),
        })
    }

    pub fn transform_up_expressions<F: FnMut(Expr) -> Result<Transformed<Expr>> + Copy>(self, f: F) -> Result<Transformed<Self>> {
        self.transform_up(|plan| plan.map_expressions(|expr| expr.transform_up(f)))
    }
}

impl TreeNode for LogicalPlan {
    fn apply_children<'n, F: FnMut(&'n Self) -> Result<TreeNodeRecursion>>(&'n self, mut f: F) -> Result<TreeNodeRecursion> {
        for child in self.children() {
            if f(child)? == TreeNodeRecursion::Stop {
                return Ok(TreeNodeRecursion::Stop);
            }
        }
        Ok(TreeNodeRecursion::Continue)
    }

    fn map_children<F: FnMut(Self) -> Result<Transformed<Self>>>(self, f: F) -> Result<Transformed<Self>> {
        Ok(match self {
            LogicalPlan::UnresolvedRelation(_) | LogicalPlan::OneRowRelation | LogicalPlan::RelationPlaceholder(_) => {
                Transformed::no(self)
            }
            LogicalPlan::Project(Project { project_list, child }) => child
                .map_elements(f)?
                .update_data(|child| LogicalPlan::Project(Project { project_list, child })),
            LogicalPlan::Filter(Filter { condition, child }) => child
                .map_elements(f)?
                .update_data(|child| LogicalPlan::Filter(Filter { condition, child })),
            LogicalPlan::SubqueryAlias(SubqueryAlias { identifier, child }) => child
                .map_elements(f)?
                .update_data(|child| LogicalPlan::SubqueryAlias(SubqueryAlias { identifier, child })),
            LogicalPlan::Expression(Expression { expr, child }) => child
                .map_elements(f)?
                .update_data(|child| LogicalPlan::Expression(Expression { expr, child })),
            LogicalPlan::Aggregate(Aggregate {
                grouping_exprs,
                aggregate_exprs,
                child,
            }) => child.map_elements(f)?.update_data(|child| {
                LogicalPlan::Aggregate(Aggregate {
                    grouping_exprs,
                    aggregate_exprs,
                    child,
                })
            }),
        })
    }
}

impl<'a> TreeNodeContainer<'a, Self> for LogicalPlan {
    fn apply_elements<F: FnMut(&'a Self) -> Result<TreeNodeRecursion>>(&'a self, mut f: F) -> Result<TreeNodeRecursion> {
        f(self)
    }

    fn map_elements<F: FnMut(Self) -> Result<Transformed<Self>>>(self, mut f: F) -> Result<Transformed<Self>> {
        f(self)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct RelationPlaceholder {
    pub name: String,
    pub output: Vec<AttributeReference>,
}

impl RelationPlaceholder {
    pub fn new(name: impl Into<String>, output: Vec<AttributeReference>) -> Self {
        Self {
            name: name.into(),
            output,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Project {
    pub project_list: Vec<Expr>,
    pub child: Arc<LogicalPlan>,
}

impl Project {
    pub fn new(project_list: Vec<Expr>, child: Arc<LogicalPlan>) -> Self {
        Self { project_list, child }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Filter {
    pub condition: Expr,
    pub child: Arc<LogicalPlan>,
}

impl Filter {
    pub fn new(condition: Expr, child: Arc<LogicalPlan>) -> Self {
        Self { condition, child }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct SubqueryAlias {
    pub identifier: String,
    pub child: Arc<LogicalPlan>,
}

impl SubqueryAlias {
    pub fn new(identifier: impl Into<String>, child: Arc<LogicalPlan>) -> Self {
        Self {
            identifier: identifier.into(),
            child,
        }
    }

    pub fn output(&self) -> Result<Vec<AttributeReference>> {
        let qualifier = vec![self.identifier.clone()];
        self.child.output().map(|output| {
            output
                .into_iter()
                .map(|attribute| attribute.with_qualifier(qualifier.clone()))
                .collect()
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Expression {
    pub expr: Expr,
    pub child: Arc<LogicalPlan>,
}

impl Expression {
    pub fn new(expr: Expr, child: Arc<LogicalPlan>) -> Self {
        Self { expr, child }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Aggregate {
    pub grouping_exprs: Vec<Expr>,
    pub aggregate_exprs: Vec<Expr>,
    pub child: Arc<LogicalPlan>,
}

impl Aggregate {
    pub fn new(grouping_exprs: Vec<Expr>, aggregate_exprs: Vec<Expr>, child: Arc<LogicalPlan>) -> Self {
        Self {
            grouping_exprs,
            aggregate_exprs,
            child,
        }
    }
}

fn project_expr_to_attribute(expr: &Expr) -> Result<AttributeReference> {
    match expr {
        Expr::Alias(Alias { child, name, expr_id }) => Ok(AttributeReference::new_with_expr_id(
            name,
            child.data_type().cloned().unwrap_or(DataType::String),
            *expr_id,
        )),
        Expr::AttributeReference(attribute) => Ok(attribute.clone()),
        Expr::UnresolvedAttribute(parts) => Ok(AttributeReference::new_with_expr_id(
            parts.last().cloned().unwrap_or_default(),
            DataType::String,
            0,
        )),
        _ => Err(Error::message(format!("expression is not a named output: {expr:?}"))),
    }
}
