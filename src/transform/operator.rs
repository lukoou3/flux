use std::fmt::Debug;
use std::sync::Arc;

use crate::config::BuildContext;
use crate::connector::LookupFunction;
use crate::core::expr::{AttributeReference, BinaryOperator, BoundReference, Expr, Operator};
use crate::core::logical_plan::{Aggregate, Expression, Filter, Generate, Join, JoinType, LogicalPlan, Project, SubqueryAlias};
use crate::core::physical_expr::{PhysicalGenerator, Predicate, Projection};
use crate::core::{Field, GenericRow, JoinedRow, Row, RowView, Schema};
use crate::error::{Error, Result};
use crate::runtime::RuntimeContext;
use crate::transform::Collector;

pub(crate) trait ProcessOperator: Debug {
    fn open(&mut self, _context: &RuntimeContext) -> Result<()> {
        Ok(())
    }

    fn process(&mut self, row: &dyn Row, collector: &mut dyn Collector) -> Result<()>;

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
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
    fn open(&mut self, context: &RuntimeContext) -> Result<()> {
        self.next.open(context)
    }

    fn process(&mut self, row: &dyn Row, collector: &mut dyn Collector) -> Result<()> {
        if self.predicate.eval(row)? {
            self.next.process(row, collector)?;
        }
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        self.next.close()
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
    fn open(&mut self, context: &RuntimeContext) -> Result<()> {
        self.next.open(context)
    }

    fn process(&mut self, row: &dyn Row, collector: &mut dyn Collector) -> Result<()> {
        self.projection.apply_target(&mut self.output_row, row)?;
        self.next.process(&self.output_row, collector)
    }

    fn close(&mut self) -> Result<()> {
        self.next.close()
    }
}

#[derive(Debug)]
struct GenerateOperator {
    generator: Box<dyn PhysicalGenerator>,
    null_row: GenericRow,
    outer: bool,
    next: Box<dyn ProcessOperator>,
}

impl GenerateOperator {
    fn new(generator: Box<dyn PhysicalGenerator>, output_len: usize, outer: bool, next: Box<dyn ProcessOperator>) -> Self {
        Self {
            generator,
            null_row: GenericRow::new_with_size(output_len),
            outer,
            next,
        }
    }
}

impl ProcessOperator for GenerateOperator {
    fn open(&mut self, context: &RuntimeContext) -> Result<()> {
        self.next.open(context)
    }

    fn process(&mut self, row: &dyn Row, collector: &mut dyn Collector) -> Result<()> {
        let rows = self.generator.generate(row)?;
        if rows.is_empty() && self.outer {
            let joined = JoinedRow::new(row, &self.null_row);
            return self.next.process(&joined, collector);
        }

        for generated in rows {
            let joined = JoinedRow::new(row, generated);
            self.next.process(&joined, collector)?;
        }
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        self.next.close()
    }
}

#[derive(Debug)]
struct LookupJoinOperator {
    key_projection: Projection,
    key_row: GenericRow,
    lookup_function: Box<dyn LookupFunction>,
    lookup_null_row: GenericRow,
    outer_join: bool,
    next: Box<dyn ProcessOperator>,
}

impl LookupJoinOperator {
    fn new(
        key_exprs: Vec<Expr>,
        input: Vec<AttributeReference>,
        lookup_function: Box<dyn LookupFunction>,
        lookup_field_count: usize,
        outer_join: bool,
        next: Box<dyn ProcessOperator>,
    ) -> Result<Self> {
        let key_projection = Projection::new_with_input_attrs(key_exprs, input)?;
        let key_row = GenericRow::new_with_size(key_projection.len());
        Ok(Self {
            key_projection,
            key_row,
            lookup_function,
            lookup_null_row: GenericRow::new_with_size(lookup_field_count),
            outer_join,
            next,
        })
    }
}

impl ProcessOperator for LookupJoinOperator {
    fn open(&mut self, context: &RuntimeContext) -> Result<()> {
        self.lookup_function
            .open(context.subtask_parallelism, context.subtask_index)?;
        self.next.open(context)
    }

    fn process(&mut self, row: &dyn Row, collector: &mut dyn Collector) -> Result<()> {
        self.key_projection.apply_target(&mut self.key_row, row)?;
        match self.lookup_function.lookup(&self.key_row)? {
            Some(rows) if !rows.is_empty() => {
                for right in rows {
                    let joined = JoinedRow::new(row, right.as_ref());
                    self.next.process(&joined, collector)?;
                }
            }
            _ if self.outer_join => {
                let joined = JoinedRow::new(row, &self.lookup_null_row);
                self.next.process(&joined, collector)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        self.lookup_function.close()?;
        self.next.close()
    }
}

pub(crate) fn build_process_operator_chain(plan: LogicalPlan, context: &BuildContext) -> Result<Box<dyn ProcessOperator>> {
    build_process_operator_chain_inner(plan, Box::new(OutOperator), context)
}

fn build_process_operator_chain_inner(
    plan: LogicalPlan,
    mut next: Box<dyn ProcessOperator>,
    context: &BuildContext,
) -> Result<Box<dyn ProcessOperator>> {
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
            LogicalPlan::Generate(Generate {
                generator,
                outer,
                generator_output,
                child,
                ..
            }) => {
                let input = child.output()?;
                let generator = BoundReference::bind_reference(generator, input)?;
                let Expr::Generator(generator) = generator else {
                    return Err(Error::message("generate operator received unresolved generator expression"));
                };
                next = Box::new(GenerateOperator::new(
                    generator.create_physical_generator()?,
                    generator_output.len(),
                    outer,
                    next,
                ));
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
            LogicalPlan::Join(join) => {
                return build_lookup_join_operator(join, next, context);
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

fn build_lookup_join_operator(
    join: Join,
    next: Box<dyn ProcessOperator>,
    context: &BuildContext,
) -> Result<Box<dyn ProcessOperator>> {
    let Join {
        left,
        right,
        join_type,
        condition,
    } = join;

    if !matches!(join_type, JoinType::Inner | JoinType::LeftOuter) {
        return Err(Error::message(format!(
            "lookup join only supports inner join and left join, got {join_type:?}"
        )));
    }

    ensure_stream_input(left.as_ref())?;
    let (lookup_name, right_output) = lookup_relation(right.as_ref())?;
    let left_output = left.output()?;
    let condition = condition.ok_or_else(|| Error::message("lookup join requires an ON condition"))?;
    let mut key_exprs = Vec::new();
    let mut lookup_keys = Vec::new();
    collect_lookup_join_keys(&condition, &left_output, &right_output, &mut key_exprs, &mut lookup_keys)?;
    if key_exprs.is_empty() {
        return Err(Error::message("lookup join requires at least one equality key"));
    }

    let lookup_provider = context
        .lookups
        .get(&lookup_name)
        .ok_or_else(|| Error::message(format!("lookup table '{lookup_name}' is not registered")))?;
    let lookup_function = lookup_provider.create_lookup_function(lookup_keys)?;
    Ok(Box::new(LookupJoinOperator::new(
        key_exprs,
        left_output,
        lookup_function,
        right_output.len(),
        matches!(join_type, JoinType::LeftOuter),
        next,
    )?))
}

fn ensure_stream_input(plan: &LogicalPlan) -> Result<()> {
    match plan {
        LogicalPlan::RelationPlaceholder(_) => Ok(()),
        LogicalPlan::SubqueryAlias(SubqueryAlias { child, .. }) => ensure_stream_input(child),
        plan => Err(Error::message(format!(
            "lookup join left input must be the streaming input table, got {plan:?}"
        ))),
    }
}

fn lookup_relation(plan: &LogicalPlan) -> Result<(String, Vec<AttributeReference>)> {
    match plan {
        LogicalPlan::LookupRelation(relation) => Ok((relation.name.clone(), relation.output.clone())),
        LogicalPlan::SubqueryAlias(SubqueryAlias { child, .. }) => match child.as_ref() {
            LogicalPlan::LookupRelation(relation) => Ok((relation.name.clone(), plan.output()?)),
            _ => Err(Error::message(format!("lookup join right side must be a lookup table, got {plan:?}"))),
        },
        _ => Err(Error::message(format!("lookup join right side must be a lookup table, got {plan:?}"))),
    }
}

fn collect_lookup_join_keys(
    expr: &Expr,
    left_output: &[AttributeReference],
    right_output: &[AttributeReference],
    key_exprs: &mut Vec<Expr>,
    lookup_keys: &mut Vec<usize>,
) -> Result<()> {
    match expr {
        Expr::BinaryOperator(BinaryOperator {
            left,
            op: Operator::And,
            right,
        }) => {
            collect_lookup_join_keys(left, left_output, right_output, key_exprs, lookup_keys)?;
            collect_lookup_join_keys(right, left_output, right_output, key_exprs, lookup_keys)
        }
        Expr::BinaryOperator(BinaryOperator {
            left,
            op: Operator::Eq,
            right,
        }) => {
            let (key_expr, lookup_key) = lookup_equality_key(left, right, left_output, right_output)?;
            key_exprs.push(key_expr);
            lookup_keys.push(lookup_key);
            Ok(())
        }
        expr => Err(Error::message(format!(
            "lookup join only supports equality keys joined by AND, got {}",
            expr.sql()
        ))),
    }
}

fn lookup_equality_key(
    left: &Expr,
    right: &Expr,
    left_output: &[AttributeReference],
    right_output: &[AttributeReference],
) -> Result<(Expr, usize)> {
    if let Some(lookup_key) = lookup_key_ordinal(right, right_output) {
        ensure_bindable_to_left(left.clone(), left_output)?;
        return Ok((left.clone(), lookup_key));
    }
    if let Some(lookup_key) = lookup_key_ordinal(left, right_output) {
        ensure_bindable_to_left(right.clone(), left_output)?;
        return Ok((right.clone(), lookup_key));
    }
    Err(Error::message(format!(
        "lookup join equality must reference one lookup table key, got {} = {}",
        left.sql(),
        right.sql()
    )))
}

fn lookup_key_ordinal(expr: &Expr, right_output: &[AttributeReference]) -> Option<usize> {
    let Expr::AttributeReference(attribute) = expr else {
        return None;
    };
    right_output
        .iter()
        .position(|right_attribute| right_attribute.expr_id == attribute.expr_id)
}

fn ensure_bindable_to_left(expr: Expr, left_output: &[AttributeReference]) -> Result<()> {
    BoundReference::bind_reference(expr, left_output.to_vec()).map(|_| ())
}

pub(crate) fn validate_row_plan(plan: &LogicalPlan) -> Result<()> {
    match plan {
        LogicalPlan::Aggregate(Aggregate { .. }) => Err(Error::message(
            "row process operator chain does not support aggregate plan; use aggregate transform instead",
        )),
        LogicalPlan::Join(join) => validate_lookup_join_plan(join),
        LogicalPlan::Generate(generate) => {
            if !generate.generator_output_check() {
                return Err(Error::message("generate output column count does not match generator schema"));
            }
            validate_row_plan(generate.child.as_ref())
        }
        LogicalPlan::LookupRelation(_) => Err(Error::message("row process operator chain does not support bare lookup relation")),
        _ => {
            for child in plan.children() {
                validate_row_plan(child)?;
            }
            Ok(())
        }
    }
}

fn validate_lookup_join_plan(join: &Join) -> Result<()> {
    if !matches!(join.join_type, JoinType::Inner | JoinType::LeftOuter) {
        return Err(Error::message(format!(
            "row process operator chain only supports inner/left lookup join, got {:?}",
            join.join_type
        )));
    }
    ensure_stream_input(join.left.as_ref())?;
    lookup_relation(join.right.as_ref()).map(|_| ())
}

pub(crate) fn output_schema_from_plan(plan: &LogicalPlan) -> Result<Schema> {
    let fields = plan
        .output()?
        .into_iter()
        .map(|attribute| Field::new(attribute.name, attribute.data_type))
        .collect::<Vec<_>>();
    Ok(Schema::new(fields))
}
