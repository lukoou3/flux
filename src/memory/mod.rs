//! Built-in shared in-process memory tables.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::core::{GenericRow, Row, RowRef, Schema, Value};
use crate::error::{Error, Result};

#[derive(Clone, Debug, Default)]
pub struct MemoryTableManager {
    tables: Arc<RwLock<HashMap<String, MemoryTableRef>>>,
}

impl MemoryTableManager {
    pub fn register_table(&self, name: impl Into<String>, schema: Schema, primary_key: Vec<usize>) -> Result<MemoryTableRef> {
        let name = name.into();
        let key = normalize_name(&name);
        let mut tables = self
            .tables
            .write()
            .map_err(|_| Error::message("memory table manager lock is poisoned"))?;
        if tables.contains_key(&key) {
            return Err(Error::message(format!("memory table '{name}' is already registered")));
        }
        let table = Arc::new(RwLock::new(MemoryTable::new(name, schema, primary_key)?));
        tables.insert(key, Arc::clone(&table));
        Ok(table)
    }

    pub fn table(&self, name: &str) -> Result<MemoryTableRef> {
        let tables = self
            .tables
            .read()
            .map_err(|_| Error::message("memory table manager lock is poisoned"))?;
        tables
            .get(&normalize_name(name))
            .cloned()
            .ok_or_else(|| Error::message(format!("memory table '{name}' is not registered")))
    }
}

pub type MemoryTableRef = Arc<RwLock<MemoryTable>>;

#[derive(Debug)]
pub struct MemoryTable {
    name: String,
    schema: Schema,
    primary_key: Vec<usize>,
    rows: HashMap<TableKey, RowRef>,
    indexes: HashMap<IndexKey, HashMap<TableKey, Vec<TableKey>>>,
}

impl MemoryTable {
    pub fn new(name: String, schema: Schema, primary_key: Vec<usize>) -> Result<Self> {
        validate_key_fields(&name, &schema, &primary_key)?;
        Ok(Self {
            name,
            schema,
            primary_key,
            rows: HashMap::new(),
            indexes: HashMap::new(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    pub fn primary_key(&self) -> &[usize] {
        &self.primary_key
    }

    pub fn upsert(&mut self, row: &dyn Row) -> Result<()> {
        self.validate_row(row)?;
        let row = GenericRow::from_row(row).into_row_ref();
        let primary_key = TableKey::from_row_keys(row.as_ref(), &self.primary_key);
        if let Some(old_row) = self.rows.get(&primary_key).cloned() {
            if rows_equal(old_row.as_ref(), row.as_ref()) {
                return Ok(());
            }
            self.remove_from_indexes(&primary_key, old_row.as_ref());
        }
        self.rows.insert(primary_key.clone(), row.clone());
        self.add_to_indexes(&primary_key, row.as_ref());
        Ok(())
    }

    pub fn ensure_index(&mut self, keys: Vec<usize>) -> Result<()> {
        validate_key_fields(&self.name, &self.schema, &keys)?;
        if keys == self.primary_key || self.indexes.contains_key(&IndexKey(keys.clone())) {
            return Ok(());
        }

        let mut index = HashMap::<TableKey, Vec<TableKey>>::new();
        for (primary_key, row) in &self.rows {
            let index_key = TableKey::from_row_keys(row.as_ref(), &keys);
            index.entry(index_key).or_default().push(primary_key.clone());
        }
        self.indexes.insert(IndexKey(keys), index);
        Ok(())
    }

    pub fn lookup(&self, keys: &[usize], key_row: &dyn Row) -> Result<Vec<RowRef>> {
        validate_key_fields(&self.name, &self.schema, keys)?;
        if key_row.len() != keys.len() {
            return Err(Error::message(format!(
                "memory table '{}' lookup key row length {} does not match key count {}",
                self.name,
                key_row.len(),
                keys.len()
            )));
        }

        let key = TableKey::from_row(key_row);
        if keys == self.primary_key {
            return Ok(self.rows.get(&key).cloned().into_iter().collect());
        }

        let Some(index) = self.indexes.get(&IndexKey(keys.to_vec())) else {
            return Err(Error::message(format!(
                "memory table '{}' secondary index [{}] is not created",
                self.name,
                keys.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
            )));
        };
        Ok(index
            .get(&key)
            .into_iter()
            .flat_map(|primary_keys| primary_keys.iter())
            .filter_map(|primary_key| self.rows.get(primary_key).cloned())
            .collect())
    }

    fn validate_row(&self, row: &dyn Row) -> Result<()> {
        if row.len() != self.schema.len() {
            return Err(Error::message(format!(
                "memory table '{}' row length {} does not match schema field count {}",
                self.name,
                row.len(),
                self.schema.len()
            )));
        }
        Ok(())
    }

    fn add_to_indexes(&mut self, primary_key: &TableKey, row: &dyn Row) {
        for (index_key, index) in &mut self.indexes {
            let key = TableKey::from_row_keys(row, &index_key.0);
            index.entry(key).or_default().push(primary_key.clone());
        }
    }

    fn remove_from_indexes(&mut self, primary_key: &TableKey, row: &dyn Row) {
        for (index_key, index) in &mut self.indexes {
            let key = TableKey::from_row_keys(row, &index_key.0);
            if let Some(primary_keys) = index.get_mut(&key) {
                primary_keys.retain(|value| value != primary_key);
                if primary_keys.is_empty() {
                    index.remove(&key);
                }
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct IndexKey(Vec<usize>);

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct TableKey(Vec<Value>);

impl TableKey {
    fn from_row(row: &dyn Row) -> Self {
        Self((0..row.len()).map(|index| row.get(index).clone()).collect())
    }

    fn from_row_keys(row: &dyn Row, keys: &[usize]) -> Self {
        Self(keys.iter().map(|index| row.get(*index).clone()).collect())
    }
}

fn validate_key_fields(name: &str, schema: &Schema, keys: &[usize]) -> Result<()> {
    if keys.is_empty() {
        return Err(Error::message(format!("memory table '{name}' requires at least one key field")));
    }
    for key in keys {
        if *key >= schema.len() {
            return Err(Error::message(format!(
                "memory table '{name}' key index {key} is out of schema field count {}",
                schema.len()
            )));
        }
    }
    Ok(())
}

fn normalize_name(name: &str) -> String {
    name.to_ascii_lowercase()
}

fn rows_equal(left: &dyn Row, right: &dyn Row) -> bool {
    left.len() == right.len() && (0..left.len()).all(|index| left.get(index) == right.get(index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Value, parse_schema};

    #[test]
    fn memory_table_upserts_and_updates_secondary_index() {
        let schema = parse_schema("id int, phone string, name string").unwrap();
        let mut table = MemoryTable::new("users".to_string(), schema, vec![0]).unwrap();
        table.ensure_index(vec![1]).unwrap();

        table
            .upsert(&GenericRow::new(vec![Value::int(1), Value::string("100"), Value::string("Alice")]))
            .unwrap();
        table
            .upsert(&GenericRow::new(vec![Value::int(1), Value::string("200"), Value::string("Alice2")]))
            .unwrap();

        let old_phone = GenericRow::new(vec![Value::string("100")]);
        assert!(table.lookup(&[1], &old_phone).unwrap().is_empty());

        let new_phone = GenericRow::new(vec![Value::string("200")]);
        let rows = table.lookup(&[1], &new_phone).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get_string(2).unwrap(), "Alice2");
    }
}
