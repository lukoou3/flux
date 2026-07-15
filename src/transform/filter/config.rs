use serde::{Deserialize, Serialize};

use crate::config::{TransformConfig, TransformOuter, TransformProvider};
use crate::core::expr::BoundReference;
use crate::core::logical_plan::Filter;
use crate::core::physical_expr::Predicate;
use crate::core::{RowView, Schema};
use crate::error::{Error, Result};
use crate::transform::{Collector, Transform};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FilterTransformConfig {
    pub condition: String,
}

#[typetag::serde(name = "filter")]
impl TransformConfig for FilterTransformConfig {
    fn validate(&self) -> Result<()> {
        if self.condition.trim().is_empty() {
            return Err(Error::message("filter transform condition is empty"));
        }
        Ok(())
    }

    fn build(&self, name: &str, _outer: &TransformOuter, input_schema: Schema) -> Result<Box<dyn TransformProvider>> {
        let filter = crate::core::sql_utils::parse_filter(&self.condition, &input_schema)?;
        Ok(Box::new(FilterTransformProvider {
            name: name.to_string(),
            condition: self.condition.clone(),
            output_schema: input_schema,
            filter,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct FilterTransformProvider {
    pub name: String,
    pub condition: String,
    pub output_schema: Schema,
    pub filter: Filter,
}

impl TransformProvider for FilterTransformProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn output_schema(&self, output: Option<&str>) -> Option<&Schema> {
        if output.is_none() { Some(&self.output_schema) } else { None }
    }

    fn create_transform(&self) -> Result<Box<dyn Transform>> {
        let condition = BoundReference::bind_reference(self.filter.condition.clone(), self.filter.child.output()?)?;
        Ok(Box::new(FilterTransform {
            predicate: Predicate::from_expr(&condition)?,
        }))
    }
}

pub struct FilterTransform {
    predicate: Predicate,
}

impl Transform for FilterTransform {
    fn process(&mut self, row: RowView<'_>, collector: &mut dyn Collector) -> Result<()> {
        if self.predicate.eval(row.as_row())? {
            collector.collect(None, row)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::config::TransformConfig;
    use crate::core::{GenericRow, RowView, Value, parse_schema};
    use crate::transform::Collector;

    use super::*;

    #[test]
    fn filter_passes_matching_rows_and_drops_others() {
        let schema = parse_schema("id int, age int").unwrap();
        let config = FilterTransformConfig {
            condition: "age >= 18".to_string(),
        };
        let outer = TransformOuter {
            inputs: vec!["source".to_string()],
            key_by: Vec::new(),
            parallelism: None,
            inner: Box::new(config.clone()),
        };
        let provider = config.build("adult_filter", &outer, schema).unwrap();
        assert_eq!(provider.output_schema(None).unwrap().to_string(), "id int, age int");

        let mut transform = provider.create_transform().unwrap();

        let adult = GenericRow::new(vec![Value::int(1), Value::int(20)]);
        let mut collector = TestCollector::default();
        transform.process(RowView::borrowed(&adult), &mut collector).unwrap();
        assert!(collector.row.is_some());

        let child = GenericRow::new(vec![Value::int(2), Value::int(12)]);
        let mut collector = TestCollector::default();
        transform.process(RowView::borrowed(&child), &mut collector).unwrap();
        assert!(collector.row.is_none());
    }

    #[test]
    fn filter_rejects_non_boolean_condition() {
        let schema = parse_schema("id int").unwrap();
        let config = FilterTransformConfig {
            condition: "id + 1".to_string(),
        };
        let outer = TransformOuter {
            inputs: vec!["source".to_string()],
            key_by: Vec::new(),
            parallelism: None,
            inner: Box::new(config.clone()),
        };

        assert!(config.build("bad_filter", &outer, schema).is_err());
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
