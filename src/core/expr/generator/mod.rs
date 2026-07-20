mod explode;

use std::any::Any;
use std::fmt::Debug;
use std::hash::{Hash, Hasher};

use itertools::{EitherOrBoth, Itertools};

use crate::core::expr::{ExpectedInputType, Expr};
use crate::core::physical_expr::PhysicalGenerator;
use crate::core::{DataType, Schema};
use crate::error::{Error, Result};

pub use explode::*;

pub trait Generator: Debug + Send + Sync + 'static {
    fn as_any(&self) -> &dyn Any;

    fn name(&self) -> &str;

    fn element_schema(&self) -> Schema;

    fn data_type(&self) -> &DataType;

    fn args(&self) -> Vec<&Expr>;

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        None
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn Generator>>;

    fn clone_box(&self) -> Box<dyn Generator>;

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

    fn create_physical_generator(&self) -> Result<Box<dyn PhysicalGenerator>>;

    fn sql(&self) -> String {
        format!("{}({})", self.name(), self.args().iter().map(|arg| arg.sql()).join(", "))
    }
}

impl Clone for Box<dyn Generator> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

impl PartialEq for Box<dyn Generator> {
    fn eq(&self, other: &Self) -> bool {
        self.as_any().type_id() == other.as_any().type_id() && self.name() == other.name() && self.args() == other.args()
    }
}

impl Eq for Box<dyn Generator> {}

impl Hash for Box<dyn Generator> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_any().type_id().hash(state);
        self.name().hash(state);
        for arg in self.args() {
            arg.hash(state);
        }
    }
}

fn expect_arg_count(name: &str, args: Vec<Expr>, expected: usize) -> Result<Vec<Expr>> {
    if args.len() == expected {
        Ok(args)
    } else {
        Err(Error::message(format!("{name} requires {expected} argument, found {}", args.len())))
    }
}
