use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::{BoxedDecoderConfig, LookupConfig, LookupProvider};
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
        Ok(Box::new(FileLookupProvider {
            name: name.to_string(),
            schema,
            format: self.format.clone(),
            path: self.path.clone(),
        }))
    }
}

#[derive(Clone, Debug)]
pub struct FileLookupProvider {
    pub name: String,
    pub schema: Schema,
    pub format: BoxedDecoderConfig,
    pub path: String,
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
        )))
    }
}

#[derive(Debug)]
pub struct FileLookupFunction {
    path: PathBuf,
    format: BoxedDecoderConfig,
    schema: Schema,
    keys: Vec<usize>,
    index: HashMap<LookupKey, Vec<RowRef>>,
}

impl FileLookupFunction {
    pub fn new(path: PathBuf, format: BoxedDecoderConfig, schema: Schema, keys: Vec<usize>) -> Self {
        Self {
            path,
            format,
            schema,
            keys,
            index: HashMap::new(),
        }
    }
}

impl LookupFunction for FileLookupFunction {
    fn open(&mut self, _subtask_parallelism: u16, _subtask_index: u16) -> Result<()> {
        self.index.clear();
        let file = File::open(&self.path)
            .map_err(|err| Error::message(format!("failed to open lookup file '{}': {err}", self.path.display())))?;
        let reader = BufReader::new(file);
        let mut decoder = self.format.build(self.schema.clone())?;

        for (line_index, line) in reader.split(b'\n').enumerate() {
            let mut line = line?;
            while matches!(line.last(), Some(b'\r')) {
                line.pop();
            }
            if line.is_empty() {
                return Err(Error::message(format!(
                    "empty lookup line {} in file '{}'",
                    line_index + 1,
                    self.path.display()
                )));
            }
            let row = decoder.decode(&line).map_err(|err| {
                Error::message(format!(
                    "failed to decode lookup file '{}' line {}: {err}",
                    self.path.display(),
                    line_index + 1
                ))
            })?;
            let key = LookupKey::from_row_keys(row.as_ref(), &self.keys);
            self.index.entry(key).or_default().push(row);
        }
        Ok(())
    }

    fn lookup<'a>(&'a mut self, key: &dyn Row) -> Result<Option<&'a [RowRef]>> {
        Ok(self.index.get(&LookupKey::from_row(key)).map(Vec::as_slice))
    }

    fn close(&mut self) -> Result<()> {
        self.index.clear();
        Ok(())
    }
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
        let provider = FileLookupProvider {
            name: "category_lookup".to_string(),
            schema,
            format: Box::new(CsvDecoderConfig),
            path: path.to_string_lossy().to_string(),
        };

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
        let provider = FileLookupProvider {
            name: "category_lookup".to_string(),
            schema,
            format: Box::new(JsonDecoderConfig),
            path: path.to_string_lossy().to_string(),
        };

        let mut function = provider.create_lookup_function(vec![0]).unwrap();
        function.open(1, 0).unwrap();

        let key = GenericRow::new(vec![Value::int(10)]);
        let rows = function.lookup(&key).unwrap().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get_string(1).unwrap(), "first");
    }

    fn write_temp_lookup_file(content: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("flux-file-lookup-{nanos}.txt"));
        std::fs::write(&path, content).unwrap();
        path
    }
}
