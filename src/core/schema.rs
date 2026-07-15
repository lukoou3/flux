use std::fmt::{Display, Formatter};
use std::str::FromStr;

use crate::core::expr::AttributeReference;
use crate::error::{Error, Result};

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum DataType {
    Null,
    Int,
    Long,
    Float,
    Double,
    Boolean,
    String,
    Date,
    Timestamp,
    Binary,
    Array(Box<DataType>),
    Struct(Vec<Field>),
}

impl DataType {
    pub fn is_numeric(&self) -> bool {
        matches!(self, DataType::Int | DataType::Long | DataType::Float | DataType::Double)
    }

    pub fn is_integral(&self) -> bool {
        matches!(self, DataType::Int | DataType::Long)
    }

    pub fn is_boolean(&self) -> bool {
        matches!(self, DataType::Boolean)
    }

    pub fn is_orderable(&self) -> bool {
        matches!(
            self,
            DataType::Null
                | DataType::Int
                | DataType::Long
                | DataType::Float
                | DataType::Double
                | DataType::Boolean
                | DataType::String
                | DataType::Date
                | DataType::Timestamp
                | DataType::Binary
        )
    }

    pub fn is_atomic(&self) -> bool {
        !matches!(self, DataType::Array(_) | DataType::Struct(_))
    }
}

impl FromStr for DataType {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "null" | "void" => Ok(DataType::Null),
            "int" | "integer" => Ok(DataType::Int),
            "long" | "bigint" => Ok(DataType::Long),
            "float" => Ok(DataType::Float),
            "double" => Ok(DataType::Double),
            "bool" | "boolean" => Ok(DataType::Boolean),
            "string" | "str" => Ok(DataType::String),
            "date" => Ok(DataType::Date),
            "timestamp" | "datetime" => Ok(DataType::Timestamp),
            "binary" | "bytes" => Ok(DataType::Binary),
            other => Err(Error::message(format!("unsupported data type '{other}'"))),
        }
    }
}

impl Display for DataType {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            DataType::Null => write!(f, "null"),
            DataType::Int => write!(f, "int"),
            DataType::Long => write!(f, "long"),
            DataType::Float => write!(f, "float"),
            DataType::Double => write!(f, "double"),
            DataType::Boolean => write!(f, "boolean"),
            DataType::String => write!(f, "string"),
            DataType::Date => write!(f, "date"),
            DataType::Timestamp => write!(f, "timestamp"),
            DataType::Binary => write!(f, "binary"),
            DataType::Array(element_type) => write!(f, "array<{element_type}>"),
            DataType::Struct(fields) => {
                write!(f, "struct<")?;
                for (index, field) in fields.iter().enumerate() {
                    if index > 0 {
                        write!(f, ",")?;
                    }
                    write!(f, "{}:{}", field.name, field.data_type)?;
                }
                write!(f, ">")
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Field {
    pub name: String,
    pub data_type: DataType,
}

impl Field {
    pub fn new(name: impl Into<String>, data_type: DataType) -> Self {
        Self {
            name: name.into(),
            data_type,
        }
    }
}

impl Display for Field {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.name, self.data_type)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Schema {
    fields: Vec<Field>,
}

impl Schema {
    pub fn new(fields: Vec<Field>) -> Self {
        Self { fields }
    }

    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    pub fn len(&self) -> usize {
        self.fields.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    pub fn field(&self, index: usize) -> &Field {
        &self.fields[index]
    }

    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|field| field.name == name)
    }

    pub fn to_attributes(&self) -> Vec<AttributeReference> {
        self.fields
            .iter()
            .map(|field| AttributeReference::new(field.name.clone(), field.data_type.clone()))
            .collect()
    }
}

impl Display for Schema {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        for (index, field) in self.fields.iter().enumerate() {
            if index > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{field}")?;
        }
        Ok(())
    }
}

pub fn parse_schema(schema: &str) -> Result<Schema> {
    let schema = schema.trim();
    if schema.is_empty() {
        return Err(Error::message("schema is empty"));
    }

    let fields = if schema.trim_start().to_ascii_lowercase().starts_with("struct<") {
        match crate::sql::parse_data_type(schema)? {
            DataType::Struct(fields) => fields,
            other => return Err(Error::message(format!("expected struct data type, got {other:?}"))),
        }
    } else {
        crate::sql::parse_table_schema(schema)?
    };

    Ok(Schema::new(fields))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_simple_schema() {
        let schema = parse_schema("id int, name string, active boolean").unwrap();
        assert_eq!(schema.len(), 3);
        assert_eq!(schema.field(0).name, "id");
        assert_eq!(schema.field(1).data_type, DataType::String);
        assert_eq!(schema.index_of("active"), Some(2));
    }

    #[test]
    fn parse_null_type() {
        let schema = parse_schema("placeholder null").unwrap();
        assert_eq!(schema.field(0).data_type, DataType::Null);
    }

    #[test]
    fn parse_date_timestamp_binary_types() {
        let schema = parse_schema("d date, ts timestamp, raw binary").unwrap();
        assert_eq!(schema.field(0).data_type, DataType::Date);
        assert_eq!(schema.field(1).data_type, DataType::Timestamp);
        assert_eq!(schema.field(2).data_type, DataType::Binary);
    }

    #[test]
    fn parse_schema_with_colon_separator() {
        let schema = parse_schema("id:int, name:string").unwrap();
        assert_eq!(schema.len(), 2);
        assert_eq!(schema.field(0).data_type, DataType::Int);
    }

    #[test]
    fn parse_schema_with_nested_complex_type() {
        let schema = parse_schema("id int, tags array<string>, profile struct<age:int,name:string>").unwrap();
        assert_eq!(schema.len(), 3);
        assert_eq!(schema.field(1).data_type, DataType::Array(Box::new(DataType::String)));
        assert_eq!(schema.field(2).data_type.to_string(), "struct<age:int,name:string>");
    }

    #[test]
    fn parse_struct_data_type_as_schema() {
        let schema = parse_schema("struct<id:int,name:string>").unwrap();
        assert_eq!(schema.to_string(), "id int, name string");
    }

    #[test]
    fn reject_duplicate_field() {
        assert!(parse_schema("id int, id long").is_err());
    }
}
