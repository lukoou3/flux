use crate::config::SinkProvider;
use crate::connector::Sink;
use crate::core::Row;
use crate::error::{Error, Result};
use crate::memory::MemoryTableRef;
use crate::runtime::RuntimeContext;

#[derive(Clone, Debug)]
pub struct MemoryTableSinkProvider {
    name: String,
    table_name: String,
    table: MemoryTableRef,
}

impl MemoryTableSinkProvider {
    pub fn new(name: String, table_name: String, table: MemoryTableRef) -> Self {
        Self { name, table_name, table }
    }
}

impl SinkProvider for MemoryTableSinkProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn create_sink(&self) -> Result<Box<dyn Sink>> {
        Ok(Box::new(MemoryTableSink {
            table_name: self.table_name.clone(),
            table: self.table.clone(),
        }))
    }
}

#[derive(Debug)]
pub struct MemoryTableSink {
    table_name: String,
    table: MemoryTableRef,
}

impl Sink for MemoryTableSink {
    fn open(&mut self, _context: &RuntimeContext) -> Result<()> {
        Ok(())
    }

    fn invoke(&mut self, row: &dyn Row) -> Result<()> {
        self.table
            .write()
            .map_err(|_| Error::message(format!("memory table '{}' lock is poisoned", self.table_name)))?
            .upsert(row)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::config::{BuildContext, LookupProvider, SinkConfig};
    use crate::connector::memory::MemoryTableLookupProvider;
    use crate::connector::memory::config::MemoryTableSinkConfig;
    use crate::core::{GenericRow, Value, parse_schema};
    use crate::memory::MemoryTableManager;

    #[test]
    fn memory_table_sink_upserts_and_lookup_reads_secondary_index() {
        let schema = parse_schema("id int, phone string, name string").unwrap();
        let memory_tables = MemoryTableManager::default();
        let table = memory_tables.register_table("users", schema.clone(), vec![0]).unwrap();
        let context = BuildContext {
            memory_tables,
            ..BuildContext::default()
        };

        let config = MemoryTableSinkConfig {
            table: "users".to_string(),
        };
        let provider = config.build("users_sink", schema.clone(), &context).unwrap();
        let mut sink = provider.create_sink().unwrap();
        sink.invoke(&GenericRow::new(vec![Value::int(1), Value::string("100"), Value::string("Alice")]))
            .unwrap();
        sink.invoke(&GenericRow::new(vec![Value::int(2), Value::string("200"), Value::string("Bob")]))
            .unwrap();

        let lookup_provider = MemoryTableLookupProvider::new("users".to_string(), schema, table);
        let mut lookup = lookup_provider.create_lookup_function(vec![1]).unwrap();
        lookup.open(1, 0).unwrap();

        let rows = lookup.lookup(&GenericRow::new(vec![Value::string("200")])).unwrap().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get_int(0).unwrap(), 2);
        assert_eq!(rows[0].get_string(2).unwrap(), "Bob");
    }

    #[test]
    fn memory_table_sink_rejects_different_schema() {
        let table_schema = parse_schema("id int, name string").unwrap();
        let input_schema = parse_schema("id int, name string, extra string").unwrap();
        let memory_tables = MemoryTableManager::default();
        memory_tables.register_table("users", table_schema, vec![0]).unwrap();
        let context = BuildContext {
            memory_tables,
            lookups: BTreeMap::new(),
            ..BuildContext::default()
        };

        let config = MemoryTableSinkConfig {
            table: "users".to_string(),
        };
        assert!(config.build("users_sink", input_schema, &context).is_err());
    }
}
