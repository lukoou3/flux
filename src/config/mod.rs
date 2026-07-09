mod format;
mod lookup;
mod sink;
mod source;
mod transform;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub use format::*;
pub use lookup::*;
pub use sink::*;
pub use source::*;
pub use transform::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppConfig {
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

impl AppConfig {
    pub fn validate(&self) -> Result<()> {
        for (name, source) in &self.sources {
            if source.schema.trim().is_empty() {
                return Err(Error::message(format!("source '{name}' has empty schema")));
            }
            source.inner.validate()?;
        }

        for (name, lookup) in &self.lookups {
            if lookup.schema.trim().is_empty() {
                return Err(Error::message(format!("lookup '{name}' has empty schema")));
            }
            lookup.inner.validate()?;
        }

        for (name, transform) in &self.transforms {
            if transform.inputs.is_empty() {
                return Err(Error::message(format!("transform '{name}' has no inputs")));
            }
            for input in &transform.inputs {
                if !self.stream_exists(input) {
                    return Err(Error::message(format!(
                        "transform '{name}' references unknown input '{input}'"
                    )));
                }
            }
            transform.inner.validate()?;
        }

        for (name, sink) in &self.sinks {
            if sink.inputs.is_empty() {
                return Err(Error::message(format!("sink '{name}' has no inputs")));
            }
            for input in &sink.inputs {
                if !self.stream_exists(input) {
                    return Err(Error::message(format!(
                        "sink '{name}' references unknown input '{input}'"
                    )));
                }
            }
            sink.inner.validate()?;
        }

        for sink_name in self.active_sink_names() {
            if !self.sinks.contains_key(sink_name) {
                return Err(Error::message(format!(
                    "active sink '{sink_name}' is not defined"
                )));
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
        let base = stream
            .split_once('.')
            .map(|(base, _)| base)
            .unwrap_or(stream);
        self.sources.contains_key(base) || self.transforms.contains_key(base)
    }
}

pub fn load_from_path(path: impl AsRef<Path>) -> Result<AppConfig> {
    let content = fs::read_to_string(path)?;
    let config: AppConfig = serde_yaml::from_str(&content)?;
    config.validate()?;
    Ok(config)
}
