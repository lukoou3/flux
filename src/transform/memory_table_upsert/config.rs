use serde::{Deserialize, Serialize};

use crate::config::{BuildContext, InputSchema, TransformConfig, TransformProvider, single_input_schema};
use crate::core::Schema;
use crate::error::{Error, Result};
use crate::memory::MemoryTableRef;
use crate::transform::Transform;
use crate::transform::memory_table_upsert::MemoryTableUpsertTransform;
use crate::transform::query::QueryPlan;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryTableUpsertTransformConfig {
    pub upsert: MemoryTableUpsertSpec,
    pub output: MemoryTableUpsertOutputSpec,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryTableUpsertSpec {
    pub table: String,
    pub sql: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryTableUpsertOutputSpec {
    pub sql: String,
}

#[typetag::serde(name = "memory_table_upsert")]
impl TransformConfig for MemoryTableUpsertTransformConfig {
    fn validate(&self) -> Result<()> {
        if self.upsert.table.trim().is_empty() {
            return Err(Error::message("memory_table_upsert upsert.table is empty"));
        }
        if self.upsert.sql.trim().is_empty() {
            return Err(Error::message("memory_table_upsert upsert.sql is empty"));
        }
        if self.output.sql.trim().is_empty() {
            return Err(Error::message("memory_table_upsert output.sql is empty"));
        }
        Ok(())
    }

    fn build(&self, name: &str, input_schemas: Vec<InputSchema>, context: &BuildContext) -> Result<Box<dyn TransformProvider>> {
        let input_schema = single_input_schema("memory_table_upsert transform", name, &input_schemas)?;
        let table = context.memory_tables.table(&self.upsert.table)?;
        let table_schema = table
            .read()
            .map_err(|_| Error::message(format!("memory table '{}' lock is poisoned", self.upsert.table)))?
            .schema()
            .clone();

        let upsert_plan = QueryPlan::compile_with_context(&self.upsert.sql, input_schema, context.clone())?;
        if upsert_plan.output_schema() != &table_schema {
            return Err(Error::message(format!(
                "memory_table_upsert transform '{name}' upsert sql output schema '{}' does not match table '{}' schema '{}'",
                upsert_plan.output_schema(),
                self.upsert.table,
                table_schema
            )));
        }

        let output_plan = QueryPlan::compile_with_context(&self.output.sql, input_schema, context.clone())?;
        Ok(Box::new(MemoryTableUpsertTransformProvider {
            name: name.to_string(),
            table_name: self.upsert.table.clone(),
            table,
            output_schema: output_plan.output_schema().clone(),
            upsert_plan,
            output_plan,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct MemoryTableUpsertTransformProvider {
    name: String,
    table_name: String,
    table: MemoryTableRef,
    output_schema: Schema,
    upsert_plan: QueryPlan,
    output_plan: QueryPlan,
}

impl TransformProvider for MemoryTableUpsertTransformProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn output_schema(&self, output: Option<&str>) -> Option<&Schema> {
        if output.is_none() { Some(&self.output_schema) } else { None }
    }

    fn create_transform(&self) -> Result<Box<dyn Transform>> {
        Ok(Box::new(MemoryTableUpsertTransform::new(
            self.table_name.clone(),
            self.table.clone(),
            self.upsert_plan.create_operator()?,
            self.output_plan.create_operator()?,
        )))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::config::{BuildContext, LookupProvider, TransformConfig};
    use crate::connector::MemoryTableLookupProvider;
    use crate::core::{GenericRow, RowRef, RowView, Session, Value, parse_schema};
    use crate::memory::MemoryTableManager;
    use crate::runtime::RuntimeContext;
    use crate::transform::Collector;

    use super::*;

    #[test]
    fn upsert_transform_outputs_after_memory_lookup_sees_written_row() {
        let input_schema = parse_schema("user_id int, phone string, name string").unwrap();
        let table_schema = parse_schema("id int, phone string, name string").unwrap();
        let context = memory_context("users", table_schema);
        let config = MemoryTableUpsertTransformConfig {
            upsert: MemoryTableUpsertSpec {
                table: "users".to_string(),
                sql: "select user_id as id, phone, name from tbl".to_string(),
            },
            output: MemoryTableUpsertOutputSpec {
                sql: "select a.user_id, b.name from tbl a left join users b on a.user_id = b.id".to_string(),
            },
        };

        let provider = config
            .build(
                "update_users",
                vec![InputSchema {
                    input: "events".to_string(),
                    schema: input_schema,
                }],
                &context,
            )
            .unwrap();
        assert_eq!(provider.output_schema(None).unwrap().to_string(), "user_id int, name string");

        let mut transform = provider.create_transform().unwrap();
        transform.open(&runtime_context()).unwrap();

        let input = GenericRow::new(vec![Value::int(1), Value::string("100"), Value::string("Alice")]);
        let mut collector = VecCollector::default();
        transform.process(RowView::borrowed(&input), &mut collector).unwrap();

        assert_eq!(collector.rows.len(), 1);
        assert_eq!(collector.rows[0].get_int(0).unwrap(), 1);
        assert_eq!(collector.rows[0].get_string(1).unwrap(), "Alice");
        transform.close().unwrap();
    }

    #[test]
    fn upsert_transform_rejects_upsert_schema_mismatch() {
        let input_schema = parse_schema("user_id int, phone string, name string").unwrap();
        let table_schema = parse_schema("id int, phone string, name string").unwrap();
        let context = memory_context("users", table_schema);
        let config = MemoryTableUpsertTransformConfig {
            upsert: MemoryTableUpsertSpec {
                table: "users".to_string(),
                sql: "select user_id as id, phone from tbl".to_string(),
            },
            output: MemoryTableUpsertOutputSpec {
                sql: "select * from tbl".to_string(),
            },
        };

        assert!(
            config
                .build(
                    "update_users",
                    vec![InputSchema {
                        input: "events".to_string(),
                        schema: input_schema,
                    }],
                    &context
                )
                .is_err()
        );
    }

    fn memory_context(name: &str, schema: Schema) -> BuildContext {
        let memory_tables = MemoryTableManager::default();
        let table = memory_tables
            .register_table(name.to_string(), schema.clone(), vec![0])
            .unwrap();
        let mut session = Session::new();
        session.register_lookup(name.to_string(), schema.clone()).unwrap();
        let mut lookups = BTreeMap::new();
        lookups.insert(
            name.to_string(),
            Box::new(MemoryTableLookupProvider::new(name.to_string(), schema, table)) as Box<dyn LookupProvider>,
        );
        BuildContext {
            session,
            lookups,
            memory_tables,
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

    fn runtime_context() -> RuntimeContext {
        RuntimeContext {
            task_name: "update_users-query-0".to_string(),
            operator_name: "update_users".to_string(),
            subtask_index: 0,
            subtask_parallelism: 1,
        }
    }
}
