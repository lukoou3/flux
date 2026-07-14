use std::fmt::Debug;
use std::sync::Arc;

use crate::core::expr::{BoundReference, Expr};
use crate::core::logical_plan::{Aggregate, Expression, Filter, LogicalPlan, Project, SubqueryAlias};
use crate::core::physical_expr::{Predicate, Projection};
use crate::core::{Field, GenericRow, Row, RowView, Schema};
use crate::error::{Error, Result};
use crate::transform::{Collector, Transform};

#[derive(Clone, Debug)]
pub struct QueryPlan {
    plan: LogicalPlan,
    output_schema: Schema,
}

impl QueryPlan {
    pub fn compile(sql: &str, input_schema: &Schema) -> Result<Self> {
        Self::from_plan(crate::core::sql_utils::sql_plan(sql, input_schema)?)
    }

    pub fn from_plan(plan: LogicalPlan) -> Result<Self> {
        reject_aggregate(&plan)?;
        let output_schema = schema_from_plan(&plan)?;
        Ok(Self { plan, output_schema })
    }

    pub fn output_schema(&self) -> &Schema {
        &self.output_schema
    }

    pub fn create_transform(&self) -> Result<QueryTransform> {
        Ok(QueryTransform {
            operator: build_operator_chain(self.plan.clone())?,
        })
    }
}

pub struct QueryTransform {
    operator: Box<dyn ProcessOperator>,
}

impl Transform for QueryTransform {
    fn process(&mut self, row: RowView<'_>, collector: &mut dyn Collector) -> Result<()> {
        self.operator.process(row.as_row(), collector)
    }
}

trait ProcessOperator: Debug {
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

fn build_operator_chain(plan: LogicalPlan) -> Result<Box<dyn ProcessOperator>> {
    build_operator_chain_inner(plan, Box::new(OutOperator))
}

fn build_operator_chain_inner(plan: LogicalPlan, mut next: Box<dyn ProcessOperator>) -> Result<Box<dyn ProcessOperator>> {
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
            LogicalPlan::Aggregate(_) => {
                return Err(Error::message("query transform does not support aggregate plan"));
            }
            LogicalPlan::UnresolvedRelation(name) => {
                return Err(Error::message(format!("query transform received unresolved relation '{name}'")));
            }
        }
    }
}

fn reject_aggregate(plan: &LogicalPlan) -> Result<()> {
    match plan {
        LogicalPlan::Aggregate(Aggregate { .. }) => Err(Error::message(
            "query transform does not support aggregate plan; use aggregate transform instead",
        )),
        _ => {
            for child in plan.children() {
                reject_aggregate(child)?;
            }
            Ok(())
        }
    }
}

fn schema_from_plan(plan: &LogicalPlan) -> Result<Schema> {
    let fields = plan
        .output()?
        .into_iter()
        .map(|attribute| Field::new(attribute.name, attribute.data_type))
        .collect::<Vec<_>>();
    Ok(Schema::new(fields))
}

#[cfg(test)]
mod tests {
    use crate::core::logical_plan::LogicalPlan;
    use crate::core::{GenericRow, RowView, Value, parse_schema};
    use crate::transform::Collector;

    use super::*;

    #[test]
    fn compile_select_where() {
        let schema = parse_schema("id int, name string, age int").unwrap();
        let plan = QueryPlan::compile("select id, name, age + 1 as age2 from tbl where age > 18", &schema).unwrap();
        assert_eq!(plan.output_schema().to_string(), "id int, name string, age2 int");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::int(1), Value::string("alice"), Value::int(20)]);
        let mut collector = TestCollector::default();
        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_int(0).unwrap(), 1);
        assert_eq!(output.get_string(1).unwrap(), "alice");
        assert_eq!(output.get_int(2).unwrap(), 21);
    }

    #[test]
    fn filter_root_drops_rows() {
        let schema = parse_schema("id int, age int").unwrap();
        let filter = crate::core::sql_utils::parse_filter("age > 18", &schema).unwrap();
        let plan = QueryPlan::from_plan(LogicalPlan::Filter(filter)).unwrap();
        assert_eq!(plan.output_schema().to_string(), "id int, age int");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::int(1), Value::int(17)]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        assert!(collector.row.is_none());
    }

    #[test]
    fn expression_root_outputs_single_field() {
        let schema = parse_schema("id int, age int").unwrap();
        let expression = crate::core::sql_utils::parse_expr("age + 1", &schema).unwrap();
        let plan = QueryPlan::from_plan(LogicalPlan::Expression(expression)).unwrap();
        assert_eq!(plan.output_schema().to_string(), "(`age` + 1) int");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::int(1), Value::int(20)]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_int(0).unwrap(), 21);
    }

    #[test]
    fn reject_aggregate_plan() {
        let schema = parse_schema("id int").unwrap();
        let aggregate = LogicalPlan::Aggregate(Aggregate::new(
            vec![],
            vec![Expr::attr("id").alias("id")],
            Arc::new(LogicalPlan::RelationPlaceholder(crate::core::logical_plan::RelationPlaceholder::new(
                "tbl",
                schema.to_attributes(),
            ))),
        ));

        assert!(QueryPlan::from_plan(aggregate).is_err());
    }

    #[derive(Default)]
    struct TestCollector {
        row: Option<crate::core::RowRef>,
    }

    impl Collector for TestCollector {
        fn collect(&mut self, output: Option<&str>, row: RowView<'_>) -> Result<()> {
            assert!(output.is_none());
            self.row = Some(row.into_row_ref());
            Ok(())
        }
    }
}
