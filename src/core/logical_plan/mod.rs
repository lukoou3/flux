use std::sync::Arc;

use crate::core::DataType;
use crate::core::expr::{Alias, AttributeReference, Expr};
use crate::error::{Error, Result};

mod display;
mod tree_node;

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum LogicalPlan {
    UnresolvedRelation(String),
    OneRowRelation,
    RelationPlaceholder(RelationPlaceholder),
    LookupRelation(LookupRelation),
    Project(Project),
    Filter(Filter),
    Generate(Generate),
    Join(Join),
    SubqueryAlias(SubqueryAlias),
    Expression(Expression),
    Aggregate(Aggregate),
}

impl LogicalPlan {
    pub fn children(&self) -> Vec<&LogicalPlan> {
        match self {
            LogicalPlan::UnresolvedRelation(_)
            | LogicalPlan::OneRowRelation
            | LogicalPlan::RelationPlaceholder(_)
            | LogicalPlan::LookupRelation(_) => Vec::new(),
            LogicalPlan::Project(Project { child, .. })
            | LogicalPlan::Filter(Filter { child, .. })
            | LogicalPlan::Generate(Generate { child, .. })
            | LogicalPlan::SubqueryAlias(SubqueryAlias { child, .. })
            | LogicalPlan::Expression(Expression { child, .. })
            | LogicalPlan::Aggregate(Aggregate { child, .. }) => vec![child.as_ref()],
            LogicalPlan::Join(Join { left, right, .. }) => vec![left.as_ref(), right.as_ref()],
        }
    }

    pub fn expressions(&self) -> Vec<&Expr> {
        match self {
            LogicalPlan::UnresolvedRelation(_)
            | LogicalPlan::OneRowRelation
            | LogicalPlan::RelationPlaceholder(_)
            | LogicalPlan::LookupRelation(_)
            | LogicalPlan::SubqueryAlias(_) => Vec::new(),
            LogicalPlan::Project(Project { project_list, .. }) => project_list.iter().collect(),
            LogicalPlan::Filter(Filter { condition, .. }) => vec![condition],
            LogicalPlan::Generate(Generate {
                generator,
                generator_output,
                ..
            }) => std::iter::once(generator).chain(generator_output).collect(),
            LogicalPlan::Join(Join { condition, .. }) => condition.iter().collect(),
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
            LogicalPlan::Generate(generate) => {
                generate.generator.resolved()
                    && generate.generator_output.iter().all(Expr::resolved)
                    && generate.child.resolved()
                    && generate.generator_output_check()
            }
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
            LogicalPlan::LookupRelation(LookupRelation { output, .. }) => Ok(output.clone()),
            LogicalPlan::Project(Project { project_list, .. }) => {
                project_list.iter().map(project_expr_to_attribute).collect::<Result<Vec<_>>>()
            }
            LogicalPlan::Filter(Filter { child, .. }) => child.output(),
            LogicalPlan::Generate(generate) => generate.output(),
            LogicalPlan::Join(Join { left, right, .. }) => {
                let mut output = left.output()?;
                output.extend(right.output()?);
                Ok(output)
            }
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
pub struct LookupRelation {
    pub name: String,
    pub output: Vec<AttributeReference>,
}

impl LookupRelation {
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
pub struct Generate {
    pub generator: Expr,
    pub unrequired_child_index: Vec<usize>,
    pub outer: bool,
    pub qualifier: Option<String>,
    pub generator_output: Vec<Expr>,
    pub child: Arc<LogicalPlan>,
}

impl Generate {
    pub fn new(
        generator: Expr,
        unrequired_child_index: Vec<usize>,
        outer: bool,
        qualifier: Option<String>,
        generator_output: Vec<Expr>,
        child: Arc<LogicalPlan>,
    ) -> Self {
        Self {
            generator,
            unrequired_child_index,
            outer,
            qualifier,
            generator_output,
            child,
        }
    }

    pub fn output(&self) -> Result<Vec<AttributeReference>> {
        let mut output = self
            .child
            .output()?
            .into_iter()
            .enumerate()
            .filter_map(|(index, attribute)| {
                if self.unrequired_child_index.contains(&index) {
                    None
                } else {
                    Some(attribute)
                }
            })
            .collect::<Vec<_>>();
        output.extend(self.qualified_generator_output()?);
        Ok(output)
    }

    pub fn resolved(&self) -> bool {
        self.generator.resolved()
            && self.generator_output.iter().all(Expr::resolved)
            && self.child.resolved()
            && self.generator_output_check()
    }

    pub fn generator_output_check(&self) -> bool {
        match &self.generator {
            Expr::Generator(generator) => generator.element_schema().len() == self.generator_output.len(),
            _ => false,
        }
    }

    fn qualified_generator_output(&self) -> Result<Vec<AttributeReference>> {
        let qualifier = self.qualifier.clone().map(|qualifier| vec![qualifier]);
        self.generator_output
            .iter()
            .map(project_expr_to_attribute)
            .map(|result| {
                result.map(|attribute| match &qualifier {
                    Some(qualifier) => attribute.with_qualifier(qualifier.clone()),
                    None => attribute,
                })
            })
            .collect()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Join {
    pub left: Arc<LogicalPlan>,
    pub right: Arc<LogicalPlan>,
    pub join_type: JoinType,
    pub condition: Option<Expr>,
}

impl Join {
    pub fn new(left: Arc<LogicalPlan>, right: Arc<LogicalPlan>, join_type: JoinType, condition: Option<Expr>) -> Self {
        Self {
            left,
            right,
            join_type,
            condition,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum JoinType {
    Inner,
    LeftOuter,
    RightOuter,
    FullOuter,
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
