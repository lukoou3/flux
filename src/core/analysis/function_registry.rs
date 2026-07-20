use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

use crate::core::DataType;
use crate::core::expr::{
    Bin, BitwiseNot, CaseWhen, Ceil, Coalesce, Concat, ConcatWs, Explode, Expr, Floor, GetArrayItem, GetJsonInt, GetJsonObject,
    GetStructField, Greatest, If, JsonToStructs, Least, Length, Lower, Pow, RegExpExtract, RegExpReplace, Round, SplitPart,
    StringReplace, StringSplit, StringTrim, Substring, UnaryMinus, Upper,
};
use crate::error::{Error, Result};

type FunctionBuilder = dyn Fn(Vec<Expr>) -> Result<Expr> + Send + Sync;

pub struct FunctionRegistry {
    builders: HashMap<String, Box<FunctionBuilder>>,
}

impl FunctionRegistry {
    pub fn new() -> Self {
        Self {
            builders: HashMap::new(),
        }
    }

    pub fn lookup_function(&self, name: &str, args: Vec<Expr>) -> Result<Expr> {
        let key = normalize_name(name);
        let Some(builder) = self.builders.get(&key) else {
            return Err(Error::message(format!("undefined function '{name}'")));
        };
        builder(args).map_err(|err| Error::message(format!("invalid arguments for function '{name}': {err}")))
    }

    pub fn register_function(&mut self, name: &str, builder: Box<FunctionBuilder>) {
        self.builders.insert(normalize_name(name), builder);
    }
}

impl Default for FunctionRegistry {
    fn default() -> Self {
        builtin_function_registry()
    }
}

static FUNCTION_REGISTRY: LazyLock<RwLock<FunctionRegistry>> = LazyLock::new(|| RwLock::new(FunctionRegistry::default()));

pub fn lookup_function(name: &str, args: Vec<Expr>) -> Result<Expr> {
    let registry = FUNCTION_REGISTRY
        .read()
        .map_err(|err| Error::message(format!("function registry lock poisoned: {err}")))?;
    registry.lookup_function(name, args)
}

pub fn register_function(name: &str, builder: Box<FunctionBuilder>) -> Result<()> {
    let mut registry = FUNCTION_REGISTRY
        .write()
        .map_err(|err| Error::message(format!("function registry lock poisoned: {err}")))?;
    registry.register_function(name, builder);
    Ok(())
}

macro_rules! register_functions {
    ($registry:expr, $($($name:literal)|+ => $builder:path),* $(,)?) => {
        $(
            $(
                $registry.register_function($name, Box::new($builder));
            )+
        )*
    };
}

macro_rules! register_cast_aliases {
    ($registry:expr, $($($name:literal)|+ => $data_type:expr),* $(,)?) => {
        $(
            $(
                $registry.register_function($name, cast_alias_builder($name, $data_type));
            )+
        )*
    };
}

fn builtin_function_registry() -> FunctionRegistry {
    let mut registry = FunctionRegistry::new();

    register_functions!(
        registry,
        "length" | "char_length" | "character_length" => Length::try_new,
        "lower" | "lcase" => Lower::try_new,
        "upper" | "ucase" => Upper::try_new,
        "substring" | "substr" => Substring::try_new,
        "trim" => StringTrim::try_new,
        "replace" => StringReplace::try_new,
        "regexp_extract" => RegExpExtract::try_new,
        "regexp_replace" => RegExpReplace::try_new,
        "concat" => Concat::try_new,
        "concat_ws" => ConcatWs::try_new,
        "split" => StringSplit::try_new,
        "split_part" => SplitPart::try_new,
        "if" => If::try_new,
        "case_when" => CaseWhen::try_new,
        "coalesce" => Coalesce::try_new,
        "nvl" => Coalesce::try_new_nvl,
        "pow" | "power" => Pow::try_new,
        "round" => Round::try_new,
        "floor" => Floor::try_new,
        "ceil" | "ceiling" => Ceil::try_new,
        "bin" => Bin::try_new,
        "negative" => UnaryMinus::try_new,
        "bit_not" => BitwiseNot::try_new,
        "least" => Least::try_new,
        "greatest" => Greatest::try_new,
        "get_struct_field" => GetStructField::try_new,
        "get_array_item" => GetArrayItem::try_new,
        "get_json_object" | "get_json_string" => GetJsonObject::try_new,
        "get_json_int" => GetJsonInt::try_new,
        "from_json" => JsonToStructs::try_new,
        "explode" => Explode::try_new,
    );

    register_cast_aliases!(
        registry,
        "int" | "integer" => DataType::Int,
        "long" | "bigint" => DataType::Long,
        "float" => DataType::Float,
        "double" => DataType::Double,
        "boolean" | "bool" => DataType::Boolean,
        "string" | "str" => DataType::String,
        "date" => DataType::Date,
        "timestamp" => DataType::Timestamp,
        "binary" | "bytes" => DataType::Binary,
    );

    registry
}

fn cast_alias_builder(name: &'static str, data_type: DataType) -> Box<FunctionBuilder> {
    Box::new(move |args| cast_alias(name, data_type.clone(), args))
}

fn cast_alias(name: &str, data_type: DataType, args: Vec<Expr>) -> Result<Expr> {
    if args.len() != 1 {
        return Err(Error::message(format!("{name} requires 1 argument, found {}", args.len())));
    }
    let mut args = args.into_iter();
    let child = args
        .next()
        .ok_or_else(|| Error::message(format!("{name} requires 1 argument")))?;
    Ok(child.cast(data_type))
}

fn normalize_name(name: &str) -> String {
    name.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_builtin_scalar_function() {
        let expr = lookup_function("length", vec![Expr::string_lit("abc")]).unwrap();
        assert_eq!(expr.sql(), "length('abc')");
        assert_eq!(expr.data_type(), Some(&DataType::Int));
    }

    #[test]
    fn lookup_cast_alias() {
        let expr = lookup_function("int", vec![Expr::string_lit("1")]).unwrap();
        assert_eq!(expr.sql(), "cast('1' as int)");
    }
}
