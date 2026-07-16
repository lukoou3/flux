use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use crate::config::{FormatConfig, SourceConfig, SourceProvider};
use crate::connector::Source;
use crate::connector::inline::InlineSource;
use crate::core::Schema;
use crate::error::{Error, Result};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InlineSourceConfig {
    pub data: InlineData,
    #[serde(default)]
    pub data_type: InlineDataType,
    pub format: FormatConfig,
    #[serde(default = "default_rows_per_second")]
    pub rows_per_second: i32,
    #[serde(default = "default_number_of_rows")]
    pub number_of_rows: i64,
    #[serde(default)]
    pub millis_per_row: u64,
}

#[typetag::serde(name = "inline")]
impl SourceConfig for InlineSourceConfig {
    fn validate(&self) -> Result<()> {
        if self.data.is_empty() {
            return Err(Error::message("inline source data is empty"));
        }
        if self.rows_per_second == 0 && self.millis_per_row == 0 {
            return Err(Error::message(
                "inline source rows_per_second must not be 0; use a negative value for unlimited rate",
            ));
        }
        Ok(())
    }

    fn build(&self, name: &str, schema: Schema) -> Result<Box<dyn SourceProvider>> {
        Ok(Box::new(InlineSourceProvider {
            name: name.to_string(),
            schema,
            config: self.clone(),
        }))
    }
}

#[derive(Clone, Debug)]
pub struct InlineSourceProvider {
    name: String,
    schema: Schema,
    config: InlineSourceConfig,
}

impl InlineSourceProvider {
    fn parse_data(&self) -> Result<Vec<Vec<u8>>> {
        self.config
            .data
            .items()?
            .into_iter()
            .map(|item| parse_data_bytes(&item, self.config.data_type))
            .collect()
    }
}

impl SourceProvider for InlineSourceProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn create_source(&self) -> Result<Box<dyn Source>> {
        Ok(Box::new(InlineSource::new(
            self.config.format.create_decoder(self.schema.clone())?,
            self.parse_data()?,
            self.config.rows_per_second,
            self.config.number_of_rows,
            self.config.millis_per_row,
        )))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum InlineData {
    One(String),
    Many(Vec<serde_yaml::Value>),
}

impl InlineData {
    fn is_empty(&self) -> bool {
        match self {
            InlineData::One(value) => value.is_empty(),
            InlineData::Many(values) => values.is_empty(),
        }
    }

    fn items(&self) -> Result<Vec<String>> {
        match self {
            InlineData::One(value) => parse_one_or_json_array(value),
            InlineData::Many(values) => values.iter().map(value_to_inline_string).collect::<Result<Vec<_>>>(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InlineDataType {
    #[default]
    String,
    Hex,
    Base64,
}

fn parse_one_or_json_array(value: &str) -> Result<Vec<String>> {
    match serde_json::from_str::<serde_json::Value>(value) {
        Ok(serde_json::Value::Array(values)) => values
            .into_iter()
            .map(json_value_to_inline_string)
            .collect::<Result<Vec<_>>>(),
        _ => Ok(vec![value.to_string()]),
    }
}

fn json_value_to_inline_string(value: serde_json::Value) -> Result<String> {
    match value {
        serde_json::Value::String(value) => Ok(value),
        value => {
            serde_json::to_string(&value).map_err(|err| Error::message(format!("failed to encode inline json value: {err}")))
        }
    }
}

fn value_to_inline_string(value: &serde_yaml::Value) -> Result<String> {
    match value {
        serde_yaml::Value::String(value) => Ok(value.clone()),
        value => serde_json::to_string(value)
            .map_err(|err| Error::message(format!("failed to encode inline yaml value as json: {err}"))),
    }
}

fn parse_data_bytes(data: &str, data_type: InlineDataType) -> Result<Vec<u8>> {
    match data_type {
        InlineDataType::String => Ok(data.as_bytes().to_vec()),
        InlineDataType::Hex => hex::decode(data).map_err(|err| Error::message(format!("invalid inline hex data: {err}"))),
        InlineDataType::Base64 => STANDARD
            .decode(data)
            .map_err(|err| Error::message(format!("invalid inline base64 data: {err}"))),
    }
}

fn default_rows_per_second() -> i32 {
    1
}

fn default_number_of_rows() -> i64 {
    i64::MAX
}

#[cfg(test)]
mod tests {
    use crate::config::FormatKind;
    use crate::connector::SourcePollResult;
    use crate::core::{Value, parse_schema};
    use crate::runtime::RuntimeContext;

    use super::*;

    #[test]
    fn inline_source_reads_yaml_array_rows() {
        let schema = parse_schema("id int, name string").unwrap();
        let config = InlineSourceConfig {
            data: InlineData::Many(vec![
                serde_yaml::Value::String("1,Alice".to_string()),
                serde_yaml::Value::String("2,Bob".to_string()),
            ]),
            data_type: InlineDataType::String,
            format: FormatConfig { kind: FormatKind::Csv },
            rows_per_second: -1,
            number_of_rows: 2,
            millis_per_row: 0,
        };

        let provider = config.build("inline", schema).unwrap();
        let mut source = provider.create_source().unwrap();
        source.open(&test_context()).unwrap();

        let SourcePollResult::Data(first) = source.poll_next().unwrap() else {
            panic!("expected first row");
        };
        let SourcePollResult::Data(second) = source.poll_next().unwrap() else {
            panic!("expected second row");
        };
        assert!(matches!(source.poll_next().unwrap(), SourcePollResult::End));
        assert_eq!(first.get(0), &Value::int(1));
        assert_eq!(first.get(1), &Value::string("Alice"));
        assert_eq!(second.get(0), &Value::int(2));
        assert_eq!(second.get(1), &Value::string("Bob"));
    }

    #[test]
    fn inline_source_decodes_base64_data() {
        let schema = parse_schema("id int, name string").unwrap();
        let config = InlineSourceConfig {
            data: InlineData::One("MyxDYXJvbA==".to_string()),
            data_type: InlineDataType::Base64,
            format: FormatConfig { kind: FormatKind::Csv },
            rows_per_second: -1,
            number_of_rows: 1,
            millis_per_row: 0,
        };

        let provider = config.build("inline", schema).unwrap();
        let mut source = provider.create_source().unwrap();
        source.open(&test_context()).unwrap();

        let SourcePollResult::Data(row) = source.poll_next().unwrap() else {
            panic!("expected row");
        };
        assert_eq!(row.get(0), &Value::int(3));
        assert_eq!(row.get(1), &Value::string("Carol"));
    }

    #[test]
    fn inline_source_splits_number_of_rows_by_subtask() {
        let schema = parse_schema("id int").unwrap();
        let config = InlineSourceConfig {
            data: InlineData::Many(vec![
                serde_yaml::Value::String("1".to_string()),
                serde_yaml::Value::String("2".to_string()),
            ]),
            data_type: InlineDataType::String,
            format: FormatConfig { kind: FormatKind::Csv },
            rows_per_second: -1,
            number_of_rows: 5,
            millis_per_row: 0,
        };

        let provider = config.build("inline", schema).unwrap();
        let mut source = provider.create_source().unwrap();
        source.open(&test_context_for(1, 2)).unwrap();

        assert!(matches!(source.poll_next().unwrap(), SourcePollResult::Data(_)));
        assert!(matches!(source.poll_next().unwrap(), SourcePollResult::Data(_)));
        assert!(matches!(source.poll_next().unwrap(), SourcePollResult::End));
    }

    fn test_context() -> RuntimeContext {
        test_context_for(0, 1)
    }

    fn test_context_for(subtask_index: u16, subtask_parallelism: u16) -> RuntimeContext {
        RuntimeContext {
            task_name: format!("inline-{subtask_index}"),
            operator_name: "inline".to_string(),
            subtask_index,
            subtask_parallelism,
        }
    }
}
