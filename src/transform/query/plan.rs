use crate::core::logical_plan::LogicalPlan;
use crate::core::{RowView, Schema, Session};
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

    pub fn compile_with_session(sql: &str, input_schema: &Schema, session: &Session) -> Result<Self> {
        Self::from_plan(crate::core::sql_utils::sql_plan_with_session(sql, input_schema, session)?)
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
    fn expression_root_runs_string_case_substring_trim_and_replace() {
        let schema = parse_schema("name string, raw string").unwrap();
        let plan = QueryPlan::compile(
            "select lower(name) as lower_name, upper(name) as upper_name, substring(name, 2, 3) as mid, trim(raw) as clean, replace(name, 'i', 'I') as replaced from tbl",
            &schema,
        )
        .unwrap();
        assert_eq!(
            plan.output_schema().to_string(),
            "lower_name string, upper_name string, mid string, clean string, replaced string"
        );

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::string("Alice"), Value::string("  ok  ")]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_string(0).unwrap(), "alice");
        assert_eq!(output.get_string(1).unwrap(), "ALICE");
        assert_eq!(output.get_string(2).unwrap(), "lic");
        assert_eq!(output.get_string(3).unwrap(), "ok");
        assert_eq!(output.get_string(4).unwrap(), "AlIce");
    }

    #[test]
    fn expression_root_runs_concat_split_and_split_part() {
        let schema = parse_schema("first string, middle string, last string, path string").unwrap();
        let plan = QueryPlan::compile(
            "select concat(first, last) as full1, concat_ws('-', first, middle, last) as full2, split(path, '/') as parts, split_part(path, '/', 2) as part from tbl",
            &schema,
        )
        .unwrap();
        assert_eq!(
            plan.output_schema().to_string(),
            "full1 string, full2 string, parts array<string>, part string"
        );

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![
            Value::string("a"),
            Value::string("b"),
            Value::string("c"),
            Value::string("aa/bb/cc"),
        ]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_string(0).unwrap(), "ac");
        assert_eq!(output.get_string(1).unwrap(), "a-b-c");
        assert_eq!(
            output.get_array(2).unwrap(),
            &[Value::string("aa"), Value::string("bb"), Value::string("cc")]
        );
        assert_eq!(output.get_string(3).unwrap(), "bb");
    }

    #[test]
    fn expression_root_runs_if_and_case_when() {
        let schema = parse_schema("id int, active boolean, score int").unwrap();
        let plan = QueryPlan::compile(
            "select if(active, id, null) as maybe_id, case when score >= 90 then 'A' when score >= 60 then 'B' else 'C' end as grade from tbl",
            &schema,
        )
        .unwrap();
        assert_eq!(plan.output_schema().to_string(), "maybe_id int, grade string");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::int(7), Value::boolean(true), Value::int(80)]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_int(0).unwrap(), 7);
        assert_eq!(output.get_string(1).unwrap(), "B");
    }

    #[test]
    fn expression_root_runs_coalesce_and_nvl() {
        let schema = parse_schema("id int, fallback long, name string").unwrap();
        let plan = QueryPlan::compile(
            "select coalesce(id, fallback, 2L) as first_id, nvl(name, 'unknown') as label from tbl",
            &schema,
        )
        .unwrap();
        assert_eq!(plan.output_schema().to_string(), "first_id long, label string");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::Null, Value::long(9), Value::Null]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_long(0).unwrap(), 9);
        assert_eq!(output.get_string(1).unwrap(), "unknown");
    }

    #[test]
    fn expression_root_runs_simple_case_and_conditional_coercion() {
        let schema = parse_schema("id int, active boolean").unwrap();
        let plan = QueryPlan::compile(
            "select case id when 1 then 'one' else 'other' end as label, if(active, id, 2L) as widened from tbl",
            &schema,
        )
        .unwrap();
        assert_eq!(plan.output_schema().to_string(), "label string, widened long");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::int(1), Value::boolean(true)]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_string(0).unwrap(), "one");
        assert_eq!(output.get_long(1).unwrap(), 1);
    }

    #[test]
    fn expression_root_runs_math_functions() {
        let schema = parse_schema("base int, exp int, value double, bits int").unwrap();
        let plan = QueryPlan::compile(
            "select pow(base, exp) as p, round(value, 1) as r, floor(value) as f, ceil(value) as c, bin(bits) as b, bin(bits, true) as bp from tbl",
            &schema,
        )
        .unwrap();
        assert_eq!(
            plan.output_schema().to_string(),
            "p double, r double, f long, c long, b string, bp string"
        );

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::int(2), Value::int(3), Value::double(12.34), Value::int(5)]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_double(0).unwrap(), 8.0);
        assert_eq!(output.get_double(1).unwrap(), 12.3);
        assert_eq!(output.get_long(2).unwrap(), 12);
        assert_eq!(output.get_long(3).unwrap(), 13);
        assert_eq!(output.get_string(4).unwrap(), "101");
        assert_eq!(output.get_string(5).unwrap(), "00000000000000000000000000000101");
    }

    #[test]
    fn expression_root_runs_arithmetic_functions() {
        let schema = parse_schema("id int, bits int, name string").unwrap();
        let plan = QueryPlan::compile(
            "select -id as neg_id, ~bits as flipped_bits, least(id, 2L, null) as low_id, greatest(name, 'Bob') as max_name from tbl",
            &schema,
        )
        .unwrap();
        assert_eq!(
            plan.output_schema().to_string(),
            "neg_id int, flipped_bits int, low_id long, max_name string"
        );

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::int(5), Value::int(5), Value::string("Alice")]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_int(0).unwrap(), -5);
        assert_eq!(output.get_int(1).unwrap(), !5);
        assert_eq!(output.get_long(2).unwrap(), 2);
        assert_eq!(output.get_string(3).unwrap(), "Bob");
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
