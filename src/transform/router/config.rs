use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::config::{InputSchema, TransformConfig, TransformOuter, TransformProvider, single_input_schema};
use crate::core::Schema;
use crate::error::{Error, Result};
use crate::transform::Transform;
use crate::transform::query::QueryPlan;
use crate::transform::router::{RouterRoutePlan, RouterTransform};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RouterTransformConfig {
    #[serde(default)]
    pub exclusive: bool,
    pub routes: Vec<RouteConfig>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RouteConfig {
    pub output: String,
    #[serde(default)]
    pub condition: Option<String>,
    #[serde(default)]
    pub sql: Option<String>,
}

#[typetag::serde(name = "router")]
impl TransformConfig for RouterTransformConfig {
    fn validate(&self) -> Result<()> {
        if self.routes.is_empty() {
            return Err(Error::message("router transform has no routes"));
        }

        for (index, route) in self.routes.iter().enumerate() {
            if route.output.trim().is_empty() {
                return Err(Error::message(format!("router route at index {index} has empty output")));
            }
            if let Some(condition) = &route.condition {
                if condition.trim().is_empty() {
                    return Err(Error::message(format!("router route '{}' has empty condition", route.output)));
                }
            }
            if let Some(sql) = &route.sql {
                if sql.trim().is_empty() {
                    return Err(Error::message(format!("router route '{}' has empty sql", route.output)));
                }
            }
        }

        Ok(())
    }

    fn output_names(&self) -> Option<Vec<String>> {
        Some(self.routes.iter().map(|route| route.output.clone()).collect())
    }

    fn build(&self, name: &str, outer: &TransformOuter, input_schemas: Vec<InputSchema>) -> Result<Box<dyn TransformProvider>> {
        let input_schema = single_input_schema("router transform", name, &input_schemas)?;
        let mut output_schemas = BTreeMap::new();
        let mut routes = Vec::with_capacity(self.routes.len());
        for route in &self.routes {
            let query = route
                .sql
                .as_deref()
                .map(|sql| QueryPlan::compile(sql, input_schema))
                .transpose()?;
            let output_schema = query
                .as_ref()
                .map(|query| query.output_schema().clone())
                .unwrap_or_else(|| input_schema.clone());
            output_schemas.insert(route.output.clone(), output_schema);
            let condition = route
                .condition
                .as_deref()
                .map(|condition| crate::core::sql_utils::parse_filter(condition, input_schema))
                .transpose()?;
            routes.push(RouterRoutePlan {
                output: route.output.clone(),
                condition,
                query,
            });
        }
        Ok(Box::new(RouterTransformProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
            key_by: outer.key_by.clone(),
            parallelism: outer.parallelism,
            exclusive: self.exclusive,
            routes,
            output_schemas,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct RouterTransformProvider {
    pub name: String,
    pub inputs: Vec<String>,
    pub key_by: Vec<String>,
    pub parallelism: Option<u16>,
    pub exclusive: bool,
    pub routes: Vec<RouterRoutePlan>,
    pub output_schemas: BTreeMap<String, Schema>,
}

impl TransformProvider for RouterTransformProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn output_schema(&self, output: Option<&str>) -> Option<&Schema> {
        match output {
            Some(output) => self.output_schemas.get(output),
            None => None,
        }
    }

    fn create_transform(&self) -> Result<Box<dyn Transform>> {
        Ok(Box::new(RouterTransform::new(self.exclusive, self.routes.clone())?))
    }
}

#[cfg(test)]
mod tests {
    use crate::config::TransformConfig;
    use crate::core::{GenericRow, RowRef, RowView, Value, parse_schema};
    use crate::transform::Collector;

    use super::*;

    #[test]
    fn router_routes_exclusively_and_runs_route_sql() {
        let schema = parse_schema("id int, name string").unwrap();
        let config = RouterTransformConfig {
            exclusive: true,
            routes: vec![
                RouteConfig {
                    output: "even".to_string(),
                    condition: Some("id % 2 = 0".to_string()),
                    sql: Some("select id + 10 as id2, upper(name) as name2 from tbl".to_string()),
                },
                RouteConfig {
                    output: "default".to_string(),
                    condition: None,
                    sql: None,
                },
            ],
        };
        let provider = build_provider(config, schema);
        assert_eq!(provider.output_schema(Some("even")).unwrap().to_string(), "id2 int, name2 string");
        assert_eq!(provider.output_schema(Some("default")).unwrap().to_string(), "id int, name string");

        let mut transform = provider.create_transform().unwrap();

        let even = GenericRow::new(vec![Value::int(2), Value::string("alice")]);
        let mut collector = TestCollector::default();
        transform.process(RowView::borrowed(&even), &mut collector).unwrap();
        assert_eq!(collector.rows.len(), 1);
        assert_eq!(collector.rows[0].0.as_deref(), Some("even"));
        assert_eq!(collector.rows[0].1.get_int(0).unwrap(), 12);
        assert_eq!(collector.rows[0].1.get_string(1).unwrap(), "ALICE");

        let odd = GenericRow::new(vec![Value::int(3), Value::string("bob")]);
        let mut collector = TestCollector::default();
        transform.process(RowView::borrowed(&odd), &mut collector).unwrap();
        assert_eq!(collector.rows.len(), 1);
        assert_eq!(collector.rows[0].0.as_deref(), Some("default"));
        assert_eq!(collector.rows[0].1.get_int(0).unwrap(), 3);
        assert_eq!(collector.rows[0].1.get_string(1).unwrap(), "bob");
    }

    #[test]
    fn router_can_emit_to_multiple_outputs_when_not_exclusive() {
        let schema = parse_schema("id int, name string").unwrap();
        let config = RouterTransformConfig {
            exclusive: false,
            routes: vec![
                RouteConfig {
                    output: "positive".to_string(),
                    condition: Some("id > 0".to_string()),
                    sql: None,
                },
                RouteConfig {
                    output: "named".to_string(),
                    condition: Some("name is not null".to_string()),
                    sql: Some("select name from tbl".to_string()),
                },
            ],
        };
        let provider = build_provider(config, schema);
        let mut transform = provider.create_transform().unwrap();
        let row = GenericRow::new(vec![Value::int(1), Value::string("alice")]);
        let mut collector = TestCollector::default();

        transform.process(RowView::borrowed(&row), &mut collector).unwrap();

        assert_eq!(collector.rows.len(), 2);
        assert_eq!(collector.rows[0].0.as_deref(), Some("positive"));
        assert_eq!(collector.rows[0].1.get_int(0).unwrap(), 1);
        assert_eq!(collector.rows[1].0.as_deref(), Some("named"));
        assert_eq!(collector.rows[1].1.get_string(0).unwrap(), "alice");
    }

    fn build_provider(config: RouterTransformConfig, schema: Schema) -> Box<dyn TransformProvider> {
        let outer = TransformOuter {
            inputs: vec!["source".to_string()],
            key_by: Vec::new(),
            parallelism: None,
            inner: Box::new(config.clone()),
        };
        config
            .build(
                "route",
                &outer,
                vec![InputSchema {
                    input: "source".to_string(),
                    schema,
                }],
            )
            .unwrap()
    }

    #[derive(Default)]
    struct TestCollector {
        rows: Vec<(Option<String>, RowRef)>,
    }

    impl Collector for TestCollector {
        fn collect(&mut self, output: Option<&str>, row: RowView<'_>) -> Result<()> {
            self.rows.push((output.map(ToString::to_string), row.into_row_ref()));
            Ok(())
        }
    }
}
