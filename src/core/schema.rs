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

    let mut fields = Vec::new();
    for raw_field in schema.split(',') {
        let raw_field = raw_field.trim();
        if raw_field.is_empty() {
            return Err(Error::message(format!("invalid empty field in schema '{schema}'")));
        }

        let mut parts = raw_field.split_whitespace();
        let name = parts
            .next()
            .ok_or_else(|| Error::message(format!("invalid field '{raw_field}'")))?;
        let data_type = parts
            .next()
            .ok_or_else(|| Error::message(format!("field '{name}' is missing type")))?;
        if parts.next().is_some() {
            return Err(Error::message(format!("field '{raw_field}' has too many parts")));
        }
        if fields.iter().any(|field: &Field| field.name == name) {
            return Err(Error::message(format!("duplicate field '{name}'")));
        }

        fields.push(Field::new(name, data_type.parse()?));
    }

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
    fn reject_duplicate_field() {
        assert!(parse_schema("id int, id long").is_err());
    }
}
