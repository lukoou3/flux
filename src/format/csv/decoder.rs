use crate::core::{DataType, GenericRow, RowRef, Schema, Value};
use crate::error::{Error, Result};
use crate::format::Decoder;

pub struct CsvDecoder {
    schema: Schema,
    record: csv::ByteRecord,
}

impl CsvDecoder {
    pub fn new(schema: Schema) -> Self {
        Self {
            schema,
            record: csv::ByteRecord::new(),
        }
    }

    fn decode_value(&self, index: usize, bytes: &[u8]) -> Result<Value> {
        if bytes.is_empty() {
            return Ok(Value::Null);
        }

        let field = self.schema.field(index);
        let text = std::str::from_utf8(bytes)
            .map_err(|err| Error::message(format!("csv field '{}' is not valid utf-8: {err}", field.name)))?;

        match field.data_type {
            DataType::Null => {
                if text.eq_ignore_ascii_case("null") {
                    Ok(Value::Null)
                } else {
                    Err(Error::message(format!("field '{}' expects null, got '{text}'", field.name)))
                }
            }
            DataType::Int => text
                .parse::<i32>()
                .map(Value::Int)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as int: {err}", field.name))),
            DataType::Long => text
                .parse::<i64>()
                .map(Value::Long)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as long: {err}", field.name))),
            DataType::Float => text
                .parse::<f32>()
                .map(Value::Float)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as float: {err}", field.name))),
            DataType::Double => text
                .parse::<f64>()
                .map(Value::Double)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as double: {err}", field.name))),
            DataType::Boolean => text
                .parse::<bool>()
                .map(Value::Boolean)
                .map_err(|err| Error::message(format!("failed to parse field '{}' as boolean: {err}", field.name))),
            DataType::String => Ok(Value::string(text)),
            DataType::Array(_) | DataType::Struct(_) => Err(Error::message(format!(
                "csv decoder does not support complex field '{}' of type {} yet",
                field.name, field.data_type
            ))),
        }
    }
}

impl Decoder for CsvDecoder {
    fn decode(&mut self, bytes: &[u8]) -> Result<RowRef> {
        self.record.clear();
        csv::ReaderBuilder::new()
            .has_headers(false)
            .from_reader(bytes)
            .read_byte_record(&mut self.record)
            .map_err(|err| Error::message(format!("failed to parse csv record: {err}")))?;

        if self.record.len() != self.schema.len() {
            return Err(Error::message(format!(
                "csv field count mismatch: expected {}, got {}",
                self.schema.len(),
                self.record.len()
            )));
        }

        let mut values = Vec::with_capacity(self.schema.len());
        for (index, field) in self.record.iter().enumerate() {
            values.push(self.decode_value(index, field)?);
        }
        Ok(GenericRow::new(values).into_row_ref())
    }
}

#[cfg(test)]
mod tests {
    use crate::core::parse_schema;
    use crate::format::Decoder;

    use super::*;

    #[test]
    fn decode_csv_row() {
        let schema = parse_schema("id int, name string, active boolean").unwrap();
        let mut decoder = CsvDecoder::new(schema);
        let row = decoder.decode(b"1,Alice,true").unwrap();
        assert_eq!(row.get_int(0).unwrap(), 1);
        assert_eq!(row.get_string(1).unwrap(), "Alice");
        assert!(row.get_boolean(2).unwrap());
    }

    #[test]
    fn decode_quoted_csv_row() {
        let schema = parse_schema("id int, name string").unwrap();
        let mut decoder = CsvDecoder::new(schema);
        let row = decoder.decode(br#"1,"Alice, Bob""#).unwrap();
        assert_eq!(row.get_string(1).unwrap(), "Alice, Bob");
    }
}
