use std::any::Any;
use std::fmt::Debug;
use std::hash::{Hash, Hasher};

use itertools::{EitherOrBoth, Itertools};

use crate::core::DataType;
use crate::core::expr::Expr;
use crate::core::physical_expr::PhysicalExpr;
use crate::error::{Error, Result};

pub trait ScalarFunction: Debug + Send + Sync + 'static {
    fn as_any(&self) -> &dyn Any;

    fn name(&self) -> &str;

    fn data_type(&self) -> &DataType;

    fn args(&self) -> Vec<&Expr>;

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        None
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>>;

    fn clone_box(&self) -> Box<dyn ScalarFunction>;

    fn foldable(&self) -> bool {
        self.args().iter().all(|arg| arg.foldable())
    }

    fn check_input_data_types(&self) -> Result<()> {
        let Some(expected_types) = self.expected_input_types() else {
            return Ok(());
        };

        let args = self.args();
        let mut errors = Vec::new();
        for (index, pair) in args.into_iter().zip_longest(expected_types.iter()).enumerate() {
            match pair {
                EitherOrBoth::Both(arg, expected) => match arg.data_type() {
                    Some(data_type) if expected.accepts_type(data_type) => {}
                    Some(data_type) => errors.push(format!(
                        "{} argument {} requires {:?}, but got {}",
                        self.name(),
                        index + 1,
                        expected,
                        data_type
                    )),
                    None => {}
                },
                EitherOrBoth::Left(_) => errors.push(format!("{} argument {} is unexpected", self.name(), index + 1)),
                EitherOrBoth::Right(_) => errors.push(format!("{} argument {} is missing", self.name(), index + 1)),
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(Error::message(errors.join(" ")))
        }
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>>;

    fn sql(&self) -> String {
        format!("{}({})", self.name(), self.args().iter().map(|arg| arg.sql()).join(", "))
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum ExpectedInputType {
    Type(DataType),
    Numeric,
    Integral,
    AnyOf(Vec<ExpectedInputType>),
}

impl ExpectedInputType {
    pub fn accepts_type(&self, data_type: &DataType) -> bool {
        match self {
            ExpectedInputType::Type(expected) => expected == data_type,
            ExpectedInputType::Numeric => data_type.is_numeric(),
            ExpectedInputType::Integral => data_type.is_integral(),
            ExpectedInputType::AnyOf(types) => types.iter().any(|expected| expected.accepts_type(data_type)),
        }
    }

    pub fn default_concrete_type(&self) -> DataType {
        match self {
            ExpectedInputType::Type(data_type) => data_type.clone(),
            ExpectedInputType::Numeric => DataType::Double,
            ExpectedInputType::Integral => DataType::Long,
            ExpectedInputType::AnyOf(types) => types
                .first()
                .map(ExpectedInputType::default_concrete_type)
                .unwrap_or(DataType::Null),
        }
    }

    pub fn is_numeric(&self) -> bool {
        match self {
            ExpectedInputType::Numeric => true,
            ExpectedInputType::Integral => true,
            ExpectedInputType::Type(data_type) => data_type.is_numeric(),
            ExpectedInputType::AnyOf(types) => types.iter().any(ExpectedInputType::is_numeric),
        }
    }
}

impl Clone for Box<dyn ScalarFunction> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

impl PartialEq for Box<dyn ScalarFunction> {
    fn eq(&self, other: &Self) -> bool {
        self.as_any().type_id() == other.as_any().type_id() && self.name() == other.name() && self.args() == other.args()
    }
}

impl Eq for Box<dyn ScalarFunction> {}

impl Hash for Box<dyn ScalarFunction> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_any().type_id().hash(state);
        self.name().hash(state);
        for arg in self.args() {
            arg.hash(state);
        }
    }
}
