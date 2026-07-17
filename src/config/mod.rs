mod format;
mod lookup;
mod memory_table;
mod sink;
mod source;
mod transform;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::parse_schema;
use crate::error::{Error, Result};
use crate::utils::size::StorageSize;

pub use format::*;
pub use lookup::*;
pub use memory_table::*;
pub use sink::*;
pub use source::*;
pub use transform::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub application: ApplicationConfig,
    #[serde(default)]
    pub logging: LoggingConfig,
    #[serde(default)]
    pub sources: BTreeMap<String, SourceOuter>,
    #[serde(default)]
    pub memory_tables: BTreeMap<String, MemoryTableConfig>,
    #[serde(default)]
    pub lookups: BTreeMap<String, LookupOuter>,
    #[serde(default)]
    pub transforms: BTreeMap<String, TransformOuter>,
    #[serde(default)]
    pub sinks: BTreeMap<String, SinkOuter>,
    #[serde(default)]
    pub active_sinks: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApplicationConfig {
    #[serde(default = "default_application_name")]
    pub name: String,
    #[serde(default = "default_application_parallelism")]
    pub parallelism: u16,
    #[serde(default = "default_channel_capacity")]
    pub channel_capacity: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoggingConfig {
    #[serde(default = "default_logging_level")]
    pub level: String,
    #[serde(default = "default_logging_console_enabled")]
    pub console_enabled: bool,
    #[serde(default = "default_logging_file")]
    pub file: PathBuf,
    #[serde(default)]
    pub rotation: LoggingRotationConfig,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoggingRotationConfig {
    #[serde(default = "default_logging_rotation_file_size")]
    pub file_size: StorageSize,
    #[serde(default = "default_logging_rotation_backup_count")]
    pub backup_count: usize,
}

impl Default for ApplicationConfig {
    fn default() -> Self {
        Self {
            name: default_application_name(),
            parallelism: default_application_parallelism(),
            channel_capacity: default_channel_capacity(),
        }
    }
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: default_logging_level(),
            console_enabled: default_logging_console_enabled(),
            file: default_logging_file(),
            rotation: LoggingRotationConfig::default(),
        }
    }
}

impl Default for LoggingRotationConfig {
    fn default() -> Self {
        Self {
            file_size: default_logging_rotation_file_size(),
            backup_count: default_logging_rotation_backup_count(),
        }
    }
}

impl AppConfig {
    pub fn validate(&self) -> Result<()> {
        self.application.validate()?;
        self.logging.validate()?;
        self.validate_unique_names()?;

        for (name, source) in &self.sources {
            parse_schema_with_context("source", name, &source.schema)?;
            source.inner.validate()?;
        }

        for (name, table) in &self.memory_tables {
            let schema = parse_schema_with_context("memory table", name, &table.schema)?;
            validate_field_names("memory table primary_key", name, &schema, &table.primary_key)?;
        }

        for (name, lookup) in &self.lookups {
            parse_schema_with_context("lookup", name, &lookup.schema)?;
            lookup.inner.validate()?;
        }

        for (name, transform) in &self.transforms {
            if transform.inputs.is_empty() {
                return Err(Error::message(format!("transform '{name}' has no inputs")));
            }
            if transform.parallelism == Some(0) {
                return Err(Error::message(format!("transform '{name}' parallelism must be greater than 0")));
            }
            for input in &transform.inputs {
                if !self.stream_exists(input) {
                    return Err(Error::message(format!("transform '{name}' references unknown input '{input}'")));
                }
            }
            transform.inner.validate()?;
        }

        for (name, sink) in &self.sinks {
            if sink.inputs.is_empty() {
                return Err(Error::message(format!("sink '{name}' has no inputs")));
            }
            if sink.parallelism == Some(0) {
                return Err(Error::message(format!("sink '{name}' parallelism must be greater than 0")));
            }
            for input in &sink.inputs {
                if !self.stream_exists(input) {
                    return Err(Error::message(format!("sink '{name}' references unknown input '{input}'")));
                }
            }
            sink.inner.validate()?;
        }

        for sink_name in self.active_sink_names() {
            if !self.sinks.contains_key(sink_name) {
                return Err(Error::message(format!("active sink '{sink_name}' is not defined")));
            }
        }

        Ok(())
    }

    pub fn active_sink_names(&self) -> Vec<&String> {
        if self.active_sinks.is_empty() {
            self.sinks.keys().collect()
        } else {
            self.active_sinks.iter().collect()
        }
    }

    fn stream_exists(&self, stream: &str) -> bool {
        let base = stream.split_once('.').map(|(base, _)| base).unwrap_or(stream);
        self.sources.contains_key(base) || self.transforms.contains_key(base)
    }

    fn validate_unique_names(&self) -> Result<()> {
        let mut names = BTreeSet::new();
        for (kind, keys) in [
            ("source", self.sources.keys().collect::<Vec<_>>()),
            ("memory_table", self.memory_tables.keys().collect::<Vec<_>>()),
            ("lookup", self.lookups.keys().collect::<Vec<_>>()),
            ("transform", self.transforms.keys().collect::<Vec<_>>()),
            ("sink", self.sinks.keys().collect::<Vec<_>>()),
        ] {
            for name in keys {
                if !names.insert(name.clone()) {
                    return Err(Error::message(format!(
                        "duplicate object name '{name}' found in {kind}; source, lookup, transform, and sink names must be globally unique"
                    )));
                }
            }
        }
        Ok(())
    }
}

impl ApplicationConfig {
    fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::message("application.name must not be empty"));
        }
        if self.parallelism == 0 {
            return Err(Error::message("application.parallelism must be greater than 0"));
        }
        if self.channel_capacity == 0 {
            return Err(Error::message("application.channel_capacity must be greater than 0"));
        }
        Ok(())
    }
}

impl LoggingConfig {
    fn validate(&self) -> Result<()> {
        validate_logging_level(&self.level)?;
        if self.file.as_os_str().is_empty() {
            return Err(Error::message("logging.file must not be empty"));
        }
        self.rotation.validate()
    }
}

impl LoggingRotationConfig {
    fn validate(&self) -> Result<()> {
        if self.file_size.as_bytes() == 0 {
            return Err(Error::message("logging.rotation.file_size must be greater than 0"));
        }
        if self.backup_count == 0 {
            return Err(Error::message("logging.rotation.backup_count must be greater than 0"));
        }
        Ok(())
    }
}

fn default_application_name() -> String {
    "flux".to_string()
}

fn default_application_parallelism() -> u16 {
    1
}

fn default_channel_capacity() -> usize {
    1024
}

fn default_logging_level() -> String {
    "info".to_string()
}

fn default_logging_console_enabled() -> bool {
    true
}

fn default_logging_file() -> PathBuf {
    PathBuf::from("./logs/flux.log")
}

fn default_logging_rotation_file_size() -> StorageSize {
    StorageSize::mb(100)
}

fn default_logging_rotation_backup_count() -> usize {
    5
}

pub fn load_from_path(path: impl AsRef<Path>) -> Result<AppConfig> {
    let content = fs::read_to_string(path)?;
    let config: AppConfig = serde_yaml::from_str(&content)?;
    config.validate()?;
    Ok(config)
}

fn parse_schema_with_context(kind: &str, name: &str, schema: &str) -> Result<crate::core::Schema> {
    parse_schema(schema).map_err(|err| Error::message(format!("invalid {kind} '{name}' schema '{schema}': {err}")))
}

fn validate_field_names(kind: &str, name: &str, schema: &crate::core::Schema, fields: &[String]) -> Result<()> {
    if fields.is_empty() {
        return Err(Error::message(format!("{kind} for '{name}' must not be empty")));
    }
    for field in fields {
        if schema.index_of(field).is_none() {
            return Err(Error::message(format!("{kind} for '{name}' references unknown field '{field}'")));
        }
    }
    Ok(())
}

fn validate_logging_level(level: &str) -> Result<()> {
    match level.trim().to_ascii_lowercase().as_str() {
        "trace" | "debug" | "info" | "warn" | "error" | "off" => Ok(()),
        _ => Err(Error::message(format!(
            "logging.level must be one of trace, debug, info, warn, error, off; got '{level}'"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_config(yaml: &str) -> AppConfig {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn reject_duplicate_names_across_sections() {
        let config = parse_config(
            r#"
sources:
  duplicated:
    type: file
    schema: "id int"
    path: data/example.csv
    format:
      type: csv
sinks:
  duplicated:
    type: print
    inputs: [duplicated]
    format:
      type: json
active_sinks: [duplicated]
"#,
        );

        assert!(config.validate().is_err());
    }

    #[test]
    fn memory_table_validates_primary_key_and_unique_name() {
        let config = parse_config(
            r#"
memory_tables:
  users:
    schema: "id int, phone string"
    primary_key: [id]
sources:
  events:
    type: file
    schema: "id int"
    path: data/events.csv
    format:
      type: csv
sinks:
  users:
    type: print
    inputs: [events]
    format:
      type: json
"#,
        );
        assert!(config.validate().is_err());

        let invalid_key = parse_config(
            r#"
memory_tables:
  users:
    schema: "id int, phone string"
    primary_key: [missing]
"#,
        );
        assert!(invalid_key.validate().is_err());
    }

    #[test]
    fn reject_zero_transform_parallelism() {
        let config = parse_config(
            r#"
sources:
  csv_file_source:
    type: file
    schema: "id int"
    path: data/example.csv
    format:
      type: csv
transforms:
  pass:
    type: passthrough
    inputs: [csv_file_source]
    parallelism: 0
sinks:
  print_sink:
    type: print
    inputs: [pass]
    format:
      type: json
active_sinks: [print_sink]
"#,
        );

        assert!(config.validate().is_err());
    }

    #[test]
    fn reject_zero_sink_parallelism() {
        let config = parse_config(
            r#"
sources:
  csv_file_source:
    type: file
    schema: "id int"
    path: data/example.csv
    format:
      type: csv
sinks:
  print_sink:
    type: print
    inputs: [csv_file_source]
    parallelism: 0
    format:
      type: json
active_sinks: [print_sink]
"#,
        );

        assert!(config.validate().is_err());
    }

    #[test]
    fn allow_sink_multiple_inputs() {
        let config = parse_config(
            r#"
sources:
  left_source:
    type: file
    schema: "id int"
    path: data/left.csv
    format:
      type: csv
  right_source:
    type: file
    schema: "id int"
    path: data/right.csv
    format:
      type: csv
sinks:
  print_sink:
    type: print
    inputs: [left_source, right_source]
    format:
      type: json
active_sinks: [print_sink]
"#,
        );

        config.validate().unwrap();
    }

    #[test]
    fn application_defaults() {
        let config = parse_config(
            r#"
sources:
  csv_file_source:
    type: file
    schema: "id int"
    path: data/example.csv
    format:
      type: csv
sinks:
  print_sink:
    type: print
    inputs: [csv_file_source]
    format:
      type: json
active_sinks: [print_sink]
"#,
        );

        assert_eq!(config.application.name, "flux");
        assert_eq!(config.application.parallelism, 1);
        assert_eq!(config.application.channel_capacity, 1024);
        assert_eq!(config.logging.level, "info");
        assert!(config.logging.console_enabled);
        assert_eq!(config.logging.file, PathBuf::from("./logs/flux.log"));
        assert_eq!(config.logging.rotation.file_size, StorageSize::mb(100));
        assert_eq!(config.logging.rotation.backup_count, 5);
        config.validate().unwrap();
    }

    #[test]
    fn reject_invalid_application_values() {
        let zero_parallelism = parse_config(
            r#"
application:
  name: flux
  parallelism: 0
  channel_capacity: 1024
"#,
        );
        assert!(zero_parallelism.validate().is_err());

        let zero_channel_capacity = parse_config(
            r#"
application:
  name: flux
  parallelism: 1
  channel_capacity: 0
"#,
        );
        assert!(zero_channel_capacity.validate().is_err());

        let empty_name = parse_config(
            r#"
application:
  name: " "
  parallelism: 1
  channel_capacity: 1024
"#,
        );
        assert!(empty_name.validate().is_err());
    }

    #[test]
    fn reject_invalid_logging_values() {
        let invalid_level = parse_config(
            r#"
logging:
  level: verbose
"#,
        );
        assert!(invalid_level.validate().is_err());

        let invalid_file_size = serde_yaml::from_str::<AppConfig>(
            r#"
logging:
  rotation:
    file_size: 10XB
"#,
        );
        assert!(invalid_file_size.is_err());

        let zero_backup_count = parse_config(
            r#"
logging:
  rotation:
    backup_count: 0
"#,
        );
        assert!(zero_backup_count.validate().is_err());
    }
}
