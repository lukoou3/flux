use crate::config::LookupProvider;
use crate::connector::LookupFunction;
use crate::core::{Row, RowRef, Schema};
use crate::error::{Error, Result};
use crate::memory::MemoryTableRef;

#[derive(Clone, Debug)]
pub struct MemoryTableLookupProvider {
    name: String,
    schema: Schema,
    table: MemoryTableRef,
}

impl MemoryTableLookupProvider {
    pub fn new(name: String, schema: Schema, table: MemoryTableRef) -> Self {
        Self { name, schema, table }
    }
}

impl LookupProvider for MemoryTableLookupProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn create_lookup_function(&self, keys: Vec<usize>) -> Result<Box<dyn LookupFunction>> {
        validate_lookup_keys(&self.name, &self.schema, &keys)?;
        Ok(Box::new(MemoryTableLookupFunction {
            table_name: self.name.clone(),
            table: self.table.clone(),
            keys,
            buffer: Vec::new(),
        }))
    }
}

#[derive(Debug)]
pub struct MemoryTableLookupFunction {
    table_name: String,
    table: MemoryTableRef,
    keys: Vec<usize>,
    buffer: Vec<RowRef>,
}

impl LookupFunction for MemoryTableLookupFunction {
    fn open(&mut self, _subtask_parallelism: u16, _subtask_index: u16) -> Result<()> {
        self.table
            .write()
            .map_err(|_| Error::message(format!("memory table '{}' lock is poisoned", self.table_name)))?
            .ensure_index(self.keys.clone())
    }

    fn lookup<'a>(&'a mut self, key: &dyn Row) -> Result<Option<&'a [RowRef]>> {
        self.buffer = self
            .table
            .read()
            .map_err(|_| Error::message(format!("memory table '{}' lock is poisoned", self.table_name)))?
            .lookup(&self.keys, key)?;
        if self.buffer.is_empty() {
            Ok(None)
        } else {
            Ok(Some(self.buffer.as_slice()))
        }
    }

    fn close(&mut self) -> Result<()> {
        self.buffer.clear();
        Ok(())
    }
}

fn validate_lookup_keys(name: &str, schema: &Schema, keys: &[usize]) -> Result<()> {
    if keys.is_empty() {
        return Err(Error::message(format!("memory lookup '{name}' requires at least one lookup key")));
    }
    for key in keys {
        if *key >= schema.len() {
            return Err(Error::message(format!(
                "memory lookup '{name}' key index {key} is out of schema field count {}",
                schema.len()
            )));
        }
    }
    Ok(())
}
