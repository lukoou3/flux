use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::config::{BoxedDecoderConfig, DecoderConfig, LookupConfig, LookupProvider};
use crate::connector::LookupFunction;
use crate::core::{Row, RowRef, Schema, Value};
use crate::error::{Error, Result};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileLookupConfig {
    pub path: String,
    pub format: BoxedDecoderConfig,
}

#[typetag::serde(name = "file")]
impl LookupConfig for FileLookupConfig {
    fn validate(&self) -> Result<()> {
        if self.path.trim().is_empty() {
            return Err(Error::message("file lookup path is empty"));
        }
        Ok(())
    }

    fn build(&self, name: &str, schema: Schema) -> Result<Box<dyn LookupProvider>> {
        Ok(Box::new(FileLookupProvider::new(
            name.to_string(),
            schema,
            self.format.clone(),
            self.path.clone(),
        )))
    }
}

#[derive(Clone, Debug)]
pub struct FileLookupProvider {
    pub name: String,
    pub schema: Schema,
    pub format: BoxedDecoderConfig,
    pub path: String,
    shared: Arc<FileLookupShared>,
}

impl FileLookupProvider {
    pub fn new(name: String, schema: Schema, format: BoxedDecoderConfig, path: String) -> Self {
        Self {
            name,
            schema,
            format,
            path,
            shared: Arc::new(FileLookupShared::default()),
        }
    }
}

impl LookupProvider for FileLookupProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn create_lookup_function(&self, keys: Vec<usize>) -> Result<Box<dyn LookupFunction>> {
        validate_lookup_keys(&self.name, &self.schema, &keys)?;
        Ok(Box::new(FileLookupFunction::new(
            PathBuf::from(&self.path),
            self.format.clone(),
            self.schema.clone(),
            keys,
            Arc::clone(&self.shared),
        )))
    }
}

#[derive(Debug, Default)]
struct FileLookupShared {
    indexes: Mutex<HashMap<LookupIndexKey, Arc<FileLookupIndex>>>,
}

#[derive(Debug)]
struct FileLookupIndex {
    rows: HashMap<LookupKey, Vec<RowRef>>,
}

impl FileLookupIndex {
    fn lookup(&self, key: &dyn Row) -> Option<&[RowRef]> {
        self.rows.get(&LookupKey::from_row(key)).map(Vec::as_slice)
    }
}

#[derive(Debug)]
pub struct FileLookupFunction {
    path: PathBuf,
    format: BoxedDecoderConfig,
    schema: Schema,
    keys: Vec<usize>,
    shared: Arc<FileLookupShared>,
    index: Option<Arc<FileLookupIndex>>,
}

impl FileLookupFunction {
    fn new(path: PathBuf, format: BoxedDecoderConfig, schema: Schema, keys: Vec<usize>, shared: Arc<FileLookupShared>) -> Self {
        Self {
            path,
            format,
            schema,
            keys,
            shared,
            index: None,
        }
    }
}

impl LookupFunction for FileLookupFunction {
    fn open(&mut self, _subtask_parallelism: u16, _subtask_index: u16) -> Result<()> {
        let index_key = LookupIndexKey { keys: self.keys.clone() };
        let mut indexes = self
            .shared
            .indexes
            .lock()
            .map_err(|_| Error::message("file lookup shared index lock is poisoned"))?;
        let index = match indexes.get(&index_key) {
            Some(index) => Arc::clone(index),
            None => {
                let index = Arc::new(load_file_lookup_index(&self.path, self.format.as_ref(), &self.schema, &self.keys)?);
                indexes.insert(index_key, Arc::clone(&index));
                index
            }
        };
        self.index = Some(index);
        Ok(())
    }

    fn lookup<'a>(&'a mut self, key: &dyn Row) -> Result<Option<&'a [RowRef]>> {
        let index = self
            .index
            .as_ref()
            .ok_or_else(|| Error::message("file lookup function is not opened"))?;
        Ok(index.lookup(key))
    }

    fn close(&mut self) -> Result<()> {
        self.index = None;
        Ok(())
    }
}

fn load_file_lookup_index(path: &Path, format: &dyn DecoderConfig, schema: &Schema, keys: &[usize]) -> Result<FileLookupIndex> {
    let file =
        File::open(path).map_err(|err| Error::message(format!("failed to open lookup file '{}': {err}", path.display())))?;
    let reader = BufReader::new(file);
    let mut decoder = format.build(schema.clone())?;
    let mut rows: HashMap<LookupKey, Vec<RowRef>> = HashMap::new();

    for (line_index, line) in reader.split(b'\n').enumerate() {
        let mut line = line?;
        while matches!(line.last(), Some(b'\r')) {
            line.pop();
        }
        if line.is_empty() {
            return Err(Error::message(format!(
                "empty lookup line {} in file '{}'",
                line_index + 1,
                path.display()
            )));
        }
        let row = decoder.decode(&line).map_err(|err| {
            Error::message(format!(
                "failed to decode lookup file '{}' line {}: {err}",
                path.display(),
                line_index + 1
            ))
        })?;
        let key = LookupKey::from_row_keys(row.as_ref(), keys);
        rows.entry(key).or_default().push(row);
    }

    Ok(FileLookupIndex { rows })
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct LookupIndexKey {
    keys: Vec<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct LookupKey(Vec<Value>);

impl LookupKey {
    fn from_row(row: &dyn Row) -> Self {
        Self((0..row.len()).map(|index| row.get(index).clone()).collect())
    }

    fn from_row_keys(row: &dyn Row, keys: &[usize]) -> Self {
        Self(keys.iter().map(|index| row.get(*index).clone()).collect())
    }
}

fn validate_lookup_keys(name: &str, schema: &Schema, keys: &[usize]) -> Result<()> {
    if keys.is_empty() {
        return Err(Error::message(format!("lookup '{name}' requires at least one lookup key")));
    }
    for key in keys {
        if *key >= schema.len() {
            return Err(Error::message(format!(
                "lookup '{name}' key index {key} is out of schema field count {}",
                schema.len()
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::core::{GenericRow, parse_schema};
    use crate::format::csv::CsvDecoderConfig;
    use crate::format::json::JsonDecoderConfig;

    use super::*;

    #[test]
    fn file_lookup_loads_csv_and_returns_multiple_rows() {
        let path = write_temp_lookup_file("10,first\n10,second\n20,other\n");
        let schema = parse_schema("cate_id int, cate_name string").unwrap();
        let provider = test_provider(schema, Box::new(CsvDecoderConfig), &path);

        let mut function = provider.create_lookup_function(vec![0]).unwrap();
        function.open(1, 0).unwrap();

        let key = GenericRow::new(vec![Value::int(10)]);
        let rows = function.lookup(&key).unwrap().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].get_string(1).unwrap(), "first");
        assert_eq!(rows[1].get_string(1).unwrap(), "second");

        let missing = GenericRow::new(vec![Value::int(99)]);
        assert!(function.lookup(&missing).unwrap().is_none());
    }

    #[test]
    fn file_lookup_loads_json() {
        let path = write_temp_lookup_file(r#"{"cate_id":10,"cate_name":"first"}"#);
        let schema = parse_schema("cate_id int, cate_name string").unwrap();
        let provider = test_provider(schema, Box::new(JsonDecoderConfig), &path);

        let mut function = provider.create_lookup_function(vec![0]).unwrap();
        function.open(1, 0).unwrap();

        let key = GenericRow::new(vec![Value::int(10)]);
        let rows = function.lookup(&key).unwrap().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get_string(1).unwrap(), "first");
    }

    #[test]
    fn file_lookup_functions_share_loaded_index() {
        let path = write_temp_lookup_file("10,first\n");
        let schema = parse_schema("cate_id int, cate_name string").unwrap();
        let provider = test_provider(schema, Box::new(CsvDecoderConfig), &path);

        let mut first = provider.create_lookup_function(vec![0]).unwrap();
        first.open(2, 0).unwrap();

        std::fs::write(&path, "10,changed\n").unwrap();
        let mut second = provider.create_lookup_function(vec![0]).unwrap();
        second.open(2, 1).unwrap();

        let key = GenericRow::new(vec![Value::int(10)]);
        let first_rows = first.lookup(&key).unwrap().unwrap();
        let second_rows = second.lookup(&key).unwrap().unwrap();
        assert_eq!(first_rows[0].get_string(1).unwrap(), "first");
        assert_eq!(second_rows[0].get_string(1).unwrap(), "first");
    }

    fn test_provider(schema: Schema, format: BoxedDecoderConfig, path: &Path) -> FileLookupProvider {
        FileLookupProvider::new("category_lookup".to_string(), schema, format, path.to_string_lossy().to_string())
    }

    fn write_temp_lookup_file(content: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("flux-file-lookup-{nanos}.txt"));
        std::fs::write(&path, content).unwrap();
        path
    }
}
