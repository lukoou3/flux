use std::sync::Arc;

use crate::core::expr::BoundReference;
use crate::core::logical_plan::{Filter, LogicalPlan, Project};
use crate::core::physical_expr::{Predicate, Projection};
use crate::core::{Field, GenericRow, RowView, Schema};
use crate::error::{Error, Result};
use crate::transform::{Collector, Transform};

#[derive(Clone, Debug)]
pub struct QueryPlan {
    project_list: Vec<crate::core::expr::Expr>,
    condition: Option<crate::core::expr::Expr>,
    output_schema: Schema,
}

impl QueryPlan {
    pub fn compile(sql: &str, input_schema: &Schema) -> Result<Self> {
        let plan = crate::core::sql_utils::sql_plan(sql, input_schema)?;
        let LogicalPlan::Project(Project { project_list, child }) = plan else {
            return Err(Error::message("query transform expects a SELECT query"));
        };

        let input_attrs = child.output()?;
        let output_schema = Schema::new(
            project_list
                .iter()
                .map(|expr| {
                    expr.to_attribute()
                        .map(|attribute| Field::new(attribute.name, attribute.data_type))
                })
                .collect::<Result<Vec<_>>>()?,
        );
        let condition = match Arc::unwrap_or_clone(child) {
            LogicalPlan::Filter(Filter { condition, .. }) => Some(condition),
            _ => None,
        };

        let project_list = BoundReference::bind_references(project_list, input_attrs.clone())?;
        let condition = condition
            .map(|condition| BoundReference::bind_reference(condition, input_attrs))
            .transpose()?;

        Ok(Self {
            project_list,
            condition,
            output_schema,
        })
    }

    pub fn output_schema(&self) -> &Schema {
        &self.output_schema
    }

    pub fn create_transform(&self) -> Result<QueryTransform> {
        let projection = Projection::new(self.project_list.clone())?;
        let predicate = self.condition.as_ref().map(Predicate::from_expr).transpose()?;
        let output_row = GenericRow::new_with_size(projection.len());
        Ok(QueryTransform {
            projection,
            predicate,
            output_row,
        })
    }
}

pub struct QueryTransform {
    projection: Projection,
    predicate: Option<Predicate>,
    output_row: GenericRow,
}

impl Transform for QueryTransform {
    fn process(&mut self, row: RowView<'_>, collector: &mut dyn Collector) -> Result<()> {
        let input = row.as_row();
        if let Some(predicate) = &self.predicate {
            if !predicate.eval(input)? {
                return Ok(());
            }
        }

        self.projection.apply_target(&mut self.output_row, input)?;
        collector.collect(None, RowView::borrowed(&self.output_row))
    }
}

#[cfg(test)]
mod tests {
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
    fn filter_drops_rows() {
        let schema = parse_schema("id int, age int").unwrap();
        let plan = QueryPlan::compile("select id from tbl where age > 18", &schema).unwrap();
        let mut transform = plan.create_transform().unwrap();
        let input = GenericRow::new(vec![Value::int(1), Value::int(17)]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        assert!(collector.row.is_none());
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
