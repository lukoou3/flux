mod format;
mod lookup;
mod sink;
mod source;
mod transform;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::parse_schema;
use crate::error::{Error, Result};

pub use format::*;
pub use lookup::*;
pub use sink::*;
pub use source::*;
pub use transform::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub application: ApplicationConfig,
    #[serde(default)]
    pub sources: BTreeMap<String, SourceOuter>,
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
    pub parallelism: usize,
    #[serde(default = "default_channel_capacity")]
    pub channel_capacity: usize,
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

impl AppConfig {
    pub fn validate(&self) -> Result<()> {
        self.application.validate()?;
        self.validate_unique_names()?;

        for (name, source) in &self.sources {
            parse_schema_with_context("source", name, &source.schema)?;
            source.inner.validate()?;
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

fn default_application_name() -> String {
    "flux".to_string()
}

fn default_application_parallelism() -> usize {
    1
}

fn default_channel_capacity() -> usize {
    1024
}

pub fn load_from_path(path: impl AsRef<Path>) -> Result<AppConfig> {
    let content = fs::read_to_string(path)?;
    let config: AppConfig = serde_yaml::from_str(&content)?;
    config.validate()?;
    Ok(config)
}

fn parse_schema_with_context(kind: &str, name: &str, schema: &str) -> Result<()> {
    parse_schema(schema)
        .map(|_| ())
        .map_err(|err| Error::message(format!("invalid {kind} '{name}' schema '{schema}': {err}")))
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
}
