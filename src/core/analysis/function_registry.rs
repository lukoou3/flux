use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

use crate::core::DataType;
use crate::core::expr::{Expr, Length};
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

fn builtin_function_registry() -> FunctionRegistry {
    let mut registry = FunctionRegistry::new();
    registry.register_function("length", Box::new(Length::create_function_expr));
    registry.register_function("char_length", Box::new(Length::create_function_expr));
    registry.register_function("character_length", Box::new(Length::create_function_expr));
    register_cast_aliases(&mut registry);
    registry
}

fn register_cast_aliases(registry: &mut FunctionRegistry) {
    for (name, data_type) in [
        ("int", DataType::Int),
        ("integer", DataType::Int),
        ("long", DataType::Long),
        ("bigint", DataType::Long),
        ("float", DataType::Float),
        ("double", DataType::Double),
        ("boolean", DataType::Boolean),
        ("bool", DataType::Boolean),
        ("string", DataType::String),
        ("str", DataType::String),
        ("date", DataType::Date),
        ("timestamp", DataType::Timestamp),
        ("binary", DataType::Binary),
        ("bytes", DataType::Binary),
    ] {
        registry.register_function(
            name,
            Box::new(move |args| {
                if args.len() != 1 {
                    return Err(Error::message(format!("{name} requires 1 argument, found {}", args.len())));
                }
                let mut args = args.into_iter();
                let child = args
                    .next()
                    .ok_or_else(|| Error::message(format!("{name} requires 1 argument")))?;
                Ok(child.cast(data_type.clone()))
            }),
        );
    }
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
