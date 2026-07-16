use std::fmt::Debug;
use std::sync::Arc;

use crate::core::expr::{BoundReference, Expr};
use crate::core::logical_plan::{Aggregate, Expression, Filter, LogicalPlan, Project, SubqueryAlias};
use crate::core::physical_expr::{Predicate, Projection};
use crate::core::{Field, GenericRow, Row, RowView, Schema};
use crate::error::{Error, Result};
use crate::transform::Collector;

pub(crate) trait ProcessOperator: Debug {
    fn process(&mut self, row: &dyn Row, collector: &mut dyn Collector) -> Result<()>;
}

#[derive(Debug)]
struct OutOperator;

impl ProcessOperator for OutOperator {
    fn process(&mut self, row: &dyn Row, collector: &mut dyn Collector) -> Result<()> {
        collector.collect(None, RowView::borrowed(row))
    }
}

#[derive(Debug)]
struct FilterOperator {
    predicate: Predicate,
    next: Box<dyn ProcessOperator>,
}

impl FilterOperator {
    fn new(predicate: Predicate, next: Box<dyn ProcessOperator>) -> Self {
        Self { predicate, next }
    }
}

impl ProcessOperator for FilterOperator {
    fn process(&mut self, row: &dyn Row, collector: &mut dyn Collector) -> Result<()> {
        if self.predicate.eval(row)? {
            self.next.process(row, collector)?;
        }
        Ok(())
    }
}

#[derive(Debug)]
struct ProjectOperator {
    projection: Projection,
    output_row: GenericRow,
    next: Box<dyn ProcessOperator>,
}

impl ProjectOperator {
    fn new(
        expressions: Vec<Expr>,
        input: Vec<crate::core::expr::AttributeReference>,
        next: Box<dyn ProcessOperator>,
    ) -> Result<Self> {
        let projection = Projection::new_with_input_attrs(expressions, input)?;
        let output_row = GenericRow::new_with_size(projection.len());
        Ok(Self {
            projection,
            output_row,
            next,
        })
    }
}

impl ProcessOperator for ProjectOperator {
    fn process(&mut self, row: &dyn Row, collector: &mut dyn Collector) -> Result<()> {
        self.projection.apply_target(&mut self.output_row, row)?;
        self.next.process(&self.output_row, collector)
    }
}

pub(crate) fn build_process_operator_chain(plan: LogicalPlan) -> Result<Box<dyn ProcessOperator>> {
    build_process_operator_chain_inner(plan, Box::new(OutOperator))
}

fn build_process_operator_chain_inner(plan: LogicalPlan, mut next: Box<dyn ProcessOperator>) -> Result<Box<dyn ProcessOperator>> {
    let mut current = plan;
    loop {
        match current {
            LogicalPlan::Filter(Filter { condition, child }) => {
                let input = child.output()?;
                let condition = BoundReference::bind_reference(condition, input)?;
                next = Box::new(FilterOperator::new(Predicate::from_expr(&condition)?, next));
                current = Arc::unwrap_or_clone(child);
            }
            LogicalPlan::Project(Project { project_list, child }) => {
                let input = child.output()?;
                next = Box::new(ProjectOperator::new(project_list, input, next)?);
                current = Arc::unwrap_or_clone(child);
            }
            LogicalPlan::Expression(Expression { expr, child }) => {
                let input = child.output()?;
                next = Box::new(ProjectOperator::new(vec![expr], input, next)?);
                current = Arc::unwrap_or_clone(child);
            }
            LogicalPlan::SubqueryAlias(SubqueryAlias { child, .. }) => {
                current = Arc::unwrap_or_clone(child);
            }
            LogicalPlan::RelationPlaceholder(_) | LogicalPlan::OneRowRelation => {
                return Ok(next);
            }
            LogicalPlan::LookupRelation(_) => {
                return Err(Error::message("process operator chain received lookup relation without lookup join"));
            }
            LogicalPlan::Join(_) => {
                return Err(Error::message("process operator chain does not support join plan yet"));
            }
            LogicalPlan::Aggregate(_) => {
                return Err(Error::message("process operator chain does not support aggregate plan"));
            }
            LogicalPlan::UnresolvedRelation(name) => {
                return Err(Error::message(format!("process operator chain received unresolved relation '{name}'")));
            }
        }
    }
}

pub(crate) fn validate_row_plan(plan: &LogicalPlan) -> Result<()> {
    match plan {
        LogicalPlan::Aggregate(Aggregate { .. }) => Err(Error::message(
            "row process operator chain does not support aggregate plan; use aggregate transform instead",
        )),
        LogicalPlan::Join(_) => Err(Error::message(
            "row process operator chain does not support join plan yet; lookup join support is not wired in",
        )),
        LogicalPlan::LookupRelation(_) => Err(Error::message("row process operator chain does not support bare lookup relation")),
        _ => {
            for child in plan.children() {
                validate_row_plan(child)?;
            }
            Ok(())
        }
    }
}

pub(crate) fn output_schema_from_plan(plan: &LogicalPlan) -> Result<Schema> {
    let fields = plan
        .output()?
        .into_iter()
        .map(|attribute| Field::new(attribute.name, attribute.data_type))
        .collect::<Vec<_>>();
    Ok(Schema::new(fields))
}
