use serde::{Deserialize, Serialize};

use crate::config::{BuildContext, SinkConfig, SinkProvider};
use crate::connector::memory::MemoryTableSinkProvider;
use crate::core::Schema;
use crate::error::{Error, Result};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryTableSinkConfig {
    pub table: String,
}

#[typetag::serde(name = "memory_table")]
impl SinkConfig for MemoryTableSinkConfig {
    fn validate(&self) -> Result<()> {
        if self.table.trim().is_empty() {
            return Err(Error::message("memory table sink table is empty"));
        }
        Ok(())
    }

    fn build(&self, name: &str, input_schema: Schema, context: &BuildContext) -> Result<Box<dyn SinkProvider>> {
        let table = context.memory_tables.table(&self.table)?;
        let table_schema = table
            .read()
            .map_err(|_| Error::message(format!("memory table '{}' lock is poisoned", self.table)))?
            .schema()
            .clone();
        if input_schema != table_schema {
            return Err(Error::message(format!(
                "memory table sink '{name}' input schema '{}' does not match table '{}' schema '{}'",
                input_schema, self.table, table_schema
            )));
        }
        Ok(Box::new(MemoryTableSinkProvider::new(name.to_string(), self.table.clone(), table)))
    }
}
