use crate::config::BuildContext;
use crate::core::logical_plan::LogicalPlan;
use crate::core::{RowView, Schema, Session};
use crate::error::Result;
use crate::transform::operator::{ProcessOperator, build_process_operator_chain, output_schema_from_plan, validate_row_plan};
use crate::transform::{Collector, Transform};

#[derive(Clone, Debug)]
pub struct QueryPlan {
    plan: LogicalPlan,
    output_schema: Schema,
    context: BuildContext,
}

impl QueryPlan {
    pub fn compile(sql: &str, input_schema: &Schema) -> Result<Self> {
        Self::from_plan(crate::core::sql_utils::sql_plan(sql, input_schema)?)
    }

    pub fn compile_with_session(sql: &str, input_schema: &Schema, session: &Session) -> Result<Self> {
        let context = BuildContext {
            session: session.clone(),
            ..BuildContext::default()
        };
        Self::compile_with_context(sql, input_schema, context)
    }

    pub fn compile_with_context(sql: &str, input_schema: &Schema, context: BuildContext) -> Result<Self> {
        Self::from_plan_with_context(
            crate::core::sql_utils::sql_plan_with_session(sql, input_schema, &context.session)?,
            context,
        )
    }

    pub fn from_plan(plan: LogicalPlan) -> Result<Self> {
        Self::from_plan_with_context(plan, BuildContext::default())
    }

    pub fn from_plan_with_context(plan: LogicalPlan, context: BuildContext) -> Result<Self> {
        validate_row_plan(&plan)?;
        let output_schema = output_schema_from_plan(&plan)?;
        Ok(Self {
            plan,
            output_schema,
            context,
        })
    }

    pub fn output_schema(&self) -> &Schema {
        &self.output_schema
    }

    pub(crate) fn create_operator(&self) -> Result<Box<dyn ProcessOperator>> {
        build_process_operator_chain(self.plan.clone(), &self.context)
    }

    pub fn create_transform(&self) -> Result<QueryTransform> {
        Ok(QueryTransform {
            operator: self.create_operator()?,
        })
    }
}

pub struct QueryTransform {
    operator: Box<dyn ProcessOperator>,
}

impl Transform for QueryTransform {
    fn open(&mut self, context: &crate::runtime::RuntimeContext) -> Result<()> {
        self.operator.open(context)
    }

    fn process(&mut self, row: RowView<'_>, collector: &mut dyn Collector) -> Result<()> {
        self.operator.process(row.as_row(), collector)
    }

    fn close(&mut self) -> Result<()> {
        self.operator.close()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};
    use std::fmt::Debug;
    use std::sync::Arc;

    use crate::config::{BuildContext, LookupProvider};
    use crate::connector::LookupFunction;
    use crate::core::expr::Expr;
    use crate::core::logical_plan::{Aggregate, LogicalPlan};
    use crate::core::{GenericRow, Row, RowRef, RowView, Schema, Value, parse_schema};
    use crate::runtime::RuntimeContext;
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
    fn expression_root_runs_regexp_functions() {
        let schema = parse_schema("name string, raw string").unwrap();
        let plan = QueryPlan::compile(
            "select regexp_extract(name, '([a-z]+)([0-9]+)', 2) as number, regexp_replace(raw, '[0-9]+', '#') as masked from tbl",
            &schema,
        )
        .unwrap();
        assert_eq!(plan.output_schema().to_string(), "number string, masked string");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::string("alice123"), Value::string("id=123,name=alice")]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_string(0).unwrap(), "123");
        assert_eq!(output.get_string(1).unwrap(), "id=#,name=alice");
    }

    #[test]
    fn expression_root_runs_json_functions() {
        let schema = parse_schema("payload string").unwrap();
        let plan = QueryPlan::compile(
            "select get_json_object(payload, '$.name') as name, get_json_int(payload, '$.age') as age, from_json(payload, 'name string, age int').age as parsed_age from tbl",
            &schema,
        )
        .unwrap();
        assert_eq!(plan.output_schema().to_string(), "name string, age long, parsed_age int");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::string(r#"{"name":"Alice","age":"42"}"#)]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        let output = collector.row.unwrap();
        assert_eq!(output.get_string(0).unwrap(), "Alice");
        assert_eq!(output.get_long(1).unwrap(), 42);
        assert_eq!(output.get_int(2).unwrap(), 42);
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
    fn query_runs_lateral_view_explode() {
        let schema = parse_schema("id int, tags array<string>").unwrap();
        let plan = QueryPlan::compile("select id, item from tbl lateral view explode(tags) e as item", &schema).unwrap();
        assert_eq!(plan.output_schema().to_string(), "id int, item string");

        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::int(1), Value::array(vec![Value::string("red"), Value::string("blue")])]);
        let mut collector = VecCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        assert_eq!(collector.rows.len(), 2);
        assert_eq!(collector.rows[0].get_int(0).unwrap(), 1);
        assert_eq!(collector.rows[0].get_string(1).unwrap(), "red");
        assert_eq!(collector.rows[1].get_int(0).unwrap(), 1);
        assert_eq!(collector.rows[1].get_string(1).unwrap(), "blue");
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

    #[test]
    fn lookup_left_join_expands_matches_and_outputs_null_when_missing() {
        let input_schema = parse_schema("id int, cate_id int").unwrap();
        let lookup_schema = parse_schema("cate_id int, cate_name string").unwrap();
        let mut rows = HashMap::new();
        rows.insert(
            10,
            vec![
                GenericRow::new(vec![Value::int(10), Value::string("first")]).into_row_ref(),
                GenericRow::new(vec![Value::int(10), Value::string("second")]).into_row_ref(),
            ],
        );
        let context = lookup_context("category_lookup", lookup_schema, rows);
        let plan = QueryPlan::compile_with_context(
            "select a.id, b.cate_name from tbl a left join category_lookup b on a.cate_id = b.cate_id",
            &input_schema,
            context,
        )
        .unwrap();
        assert_eq!(plan.output_schema().to_string(), "id int, cate_name string");

        let mut transform = plan.create_transform().unwrap();
        transform.open(&runtime_context()).unwrap();

        let mut collector = VecCollector::default();
        let matched = GenericRow::new(vec![Value::int(1), Value::int(10)]);
        transform.process(RowView::borrowed(&matched), &mut collector).unwrap();

        assert_eq!(collector.rows.len(), 2);
        assert_eq!(collector.rows[0].get_int(0).unwrap(), 1);
        assert_eq!(collector.rows[0].get_string(1).unwrap(), "first");
        assert_eq!(collector.rows[1].get_int(0).unwrap(), 1);
        assert_eq!(collector.rows[1].get_string(1).unwrap(), "second");

        let missing = GenericRow::new(vec![Value::int(2), Value::int(99)]);
        transform.process(RowView::borrowed(&missing), &mut collector).unwrap();

        assert_eq!(collector.rows.len(), 3);
        assert_eq!(collector.rows[2].get_int(0).unwrap(), 2);
        assert!(collector.rows[2].is_null(1));
        transform.close().unwrap();
    }

    #[test]
    fn lookup_inner_join_drops_missing_rows() {
        let input_schema = parse_schema("id int, cate_id int").unwrap();
        let lookup_schema = parse_schema("cate_id int, cate_name string").unwrap();
        let context = lookup_context("category_lookup", lookup_schema, HashMap::new());
        let plan = QueryPlan::compile_with_context(
            "select a.id, b.cate_name from tbl a join category_lookup b on a.cate_id = b.cate_id",
            &input_schema,
            context,
        )
        .unwrap();

        let mut transform = plan.create_transform().unwrap();
        let mut collector = VecCollector::default();
        let missing = GenericRow::new(vec![Value::int(2), Value::int(99)]);
        transform.process(RowView::borrowed(&missing), &mut collector).unwrap();

        assert!(collector.rows.is_empty());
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

    #[derive(Default)]
    struct VecCollector {
        rows: Vec<RowRef>,
    }

    impl Collector for VecCollector {
        fn collect(&mut self, output: Option<&str>, row: RowView<'_>) -> Result<()> {
            assert!(output.is_none());
            self.rows.push(row.into_row_ref());
            Ok(())
        }
    }

    fn lookup_context(name: &str, schema: Schema, rows: HashMap<i32, Vec<RowRef>>) -> BuildContext {
        let mut session = crate::core::Session::new();
        session.register_lookup(name.to_string(), schema.clone()).unwrap();
        let mut lookups = BTreeMap::new();
        lookups.insert(name.to_string(), Box::new(TestLookupProvider { schema, rows }) as Box<dyn LookupProvider>);
        BuildContext {
            session,
            lookups,
            ..BuildContext::default()
        }
    }

    fn runtime_context() -> RuntimeContext {
        RuntimeContext {
            task_name: "query-0".to_string(),
            operator_name: "query".to_string(),
            subtask_index: 0,
            subtask_parallelism: 1,
        }
    }

    #[derive(Clone, Debug)]
    struct TestLookupProvider {
        schema: Schema,
        rows: HashMap<i32, Vec<RowRef>>,
    }

    impl LookupProvider for TestLookupProvider {
        fn name(&self) -> &str {
            "category_lookup"
        }

        fn schema(&self) -> &Schema {
            &self.schema
        }

        fn create_lookup_function(&self, keys: Vec<usize>) -> Result<Box<dyn LookupFunction>> {
            assert_eq!(keys, vec![0]);
            Ok(Box::new(TestLookupFunction { rows: self.rows.clone() }))
        }
    }

    #[derive(Debug)]
    struct TestLookupFunction {
        rows: HashMap<i32, Vec<RowRef>>,
    }

    impl LookupFunction for TestLookupFunction {
        fn lookup<'a>(&'a mut self, key: &dyn Row) -> Result<Option<&'a [RowRef]>> {
            Ok(self.rows.get(&key.get_int(0)?).map(Vec::as_slice))
        }
    }
}
