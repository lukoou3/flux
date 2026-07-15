use crate::core::logical_plan::LogicalPlan;
use crate::core::{RowView, Schema};
use crate::error::Result;
use crate::transform::operator::{ProcessOperator, build_process_operator_chain, output_schema_from_plan, validate_row_plan};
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
        validate_row_plan(&plan)?;
        let output_schema = output_schema_from_plan(&plan)?;
        Ok(Self { plan, output_schema })
    }

    pub fn output_schema(&self) -> &Schema {
        &self.output_schema
    }

    pub fn create_transform(&self) -> Result<QueryTransform> {
        Ok(QueryTransform {
            operator: build_process_operator_chain(self.plan.clone())?,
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::core::expr::Expr;
    use crate::core::logical_plan::{Aggregate, LogicalPlan};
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
    fn expression_root_runs_scalar_function() {
        let schema = parse_schema("name string").unwrap();
        let expression = crate::core::sql_utils::parse_expr("length(name)", &schema).unwrap();
        let plan = QueryPlan::from_plan(LogicalPlan::Expression(expression)).unwrap();
        assert_eq!(plan.output_schema().to_string(), "length(`name`) int");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::string("alice")]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_int(0).unwrap(), 5);
    }

    #[test]
    fn expression_root_runs_cast_alias_function() {
        let schema = parse_schema("id string").unwrap();
        let expression = crate::core::sql_utils::parse_expr("int(id)", &schema).unwrap();
        let plan = QueryPlan::from_plan(LogicalPlan::Expression(expression)).unwrap();
        assert_eq!(plan.output_schema().to_string(), "id int");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::string("42")]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_int(0).unwrap(), 42);
    }

    #[test]
    fn expression_root_runs_complex_type_extractors() {
        let schema = parse_schema("profile struct<age:int,name:string>, tags array<string>").unwrap();
        let plan = QueryPlan::compile("select profile.name, tags[1] as tag from tbl", &schema).unwrap();
        assert_eq!(plan.output_schema().to_string(), "name string, tag string");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![
            Value::struct_from_values(vec![Value::int(20), Value::string("Alice")]),
            Value::array(vec![Value::string("red"), Value::string("blue")]),
        ]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_string(0).unwrap(), "Alice");
        assert_eq!(output.get_string(1).unwrap(), "blue");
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
