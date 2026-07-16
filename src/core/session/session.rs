use std::collections::HashMap;

use crate::core::Schema;
use crate::core::logical_plan::{LogicalPlan, LookupRelation, RelationPlaceholder};
use crate::error::{Error, Result};

#[derive(Clone, Debug, Default)]
pub struct Session {
    tables: HashMap<String, TableEntry>,
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_temp_view(&mut self, name: impl Into<String>, schema: Schema) -> Result<()> {
        self.register_table(name, TableKind::TempView, schema)
    }

    pub fn register_lookup(&mut self, name: impl Into<String>, schema: Schema) -> Result<()> {
        self.register_table(name, TableKind::Lookup, schema)
    }

    pub fn resolve_relation(&self, name: &str) -> Option<LogicalPlan> {
        self.tables.get(&normalize_name(name)).map(|entry| match entry.kind {
            TableKind::TempView => {
                LogicalPlan::RelationPlaceholder(RelationPlaceholder::new(entry.name.clone(), entry.schema.to_attributes()))
            }
            TableKind::Lookup => {
                LogicalPlan::LookupRelation(LookupRelation::new(entry.name.clone(), entry.schema.to_attributes()))
            }
        })
    }

    fn register_table(&mut self, name: impl Into<String>, kind: TableKind, schema: Schema) -> Result<()> {
        let name = name.into();
        let key = normalize_name(&name);
        if let Some(existing) = self.tables.get(&key) {
            return Err(Error::message(format!(
                "table '{}' is already registered as {:?}",
                existing.name, existing.kind
            )));
        }
        self.tables.insert(key, TableEntry { name, kind, schema });
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TableEntry {
    name: String,
    kind: TableKind,
    schema: Schema,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TableKind {
    TempView,
    Lookup,
}

fn normalize_name(name: &str) -> String {
    name.to_ascii_lowercase()
}
