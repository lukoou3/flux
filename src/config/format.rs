use serde::{Deserialize, Serialize};

use crate::core::Schema;
use crate::error::{Error, Result};
use crate::format::csv::CsvDecoder;
use crate::format::json::JsonEncoder;
use crate::format::{Decoder, Encoder};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FormatConfig {
    #[serde(rename = "type")]
    pub kind: FormatKind,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatKind {
    Csv,
    Json,
}

impl FormatConfig {
    pub fn create_decoder(&self, schema: Schema) -> Result<Box<dyn Decoder>> {
        match self.kind {
            FormatKind::Csv => Ok(Box::new(CsvDecoder::new(schema))),
            FormatKind::Json => Err(Error::message("json decoder is not implemented yet")),
        }
    }

    pub fn create_encoder(&self, schema: Schema) -> Result<Box<dyn Encoder>> {
        match self.kind {
            FormatKind::Csv => Err(Error::message("csv encoder is not implemented yet")),
            FormatKind::Json => Ok(Box::new(JsonEncoder::new(schema))),
        }
    }
}
