use std::any::Any;
use std::fmt::Debug;
use std::hash::{Hash, Hasher};

use itertools::Itertools;

use crate::core::DataType;
use crate::core::expr::Expr;
use crate::core::physical_expr::PhysicalExpr;
use crate::error::Result;

pub trait ScalarFunction: Debug + Send + Sync + 'static {
    fn as_any(&self) -> &dyn Any;

    fn name(&self) -> &str;

    fn data_type(&self) -> &DataType;

    fn args(&self) -> Vec<&Expr>;

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>>;

    fn clone_box(&self) -> Box<dyn ScalarFunction>;

    fn foldable(&self) -> bool {
        self.args().iter().all(|arg| arg.foldable())
    }

    fn check_input_data_types(&self) -> Result<()> {
        Ok(())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>>;

    fn sql(&self) -> String {
        format!("{}({})", self.name(), self.args().iter().map(|arg| arg.sql()).join(", "))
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
