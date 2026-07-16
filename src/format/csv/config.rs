use serde::{Deserialize, Serialize};

use crate::config::DecoderConfig;
use crate::core::Schema;
use crate::error::Result;
use crate::format::Decoder;
use crate::format::csv::CsvDecoder;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CsvDecoderConfig;

#[typetag::serde(name = "csv")]
impl DecoderConfig for CsvDecoderConfig {
    fn build(&self, schema: Schema) -> Result<Box<dyn Decoder>> {
        Ok(Box::new(CsvDecoder::new(schema)))
    }
}
