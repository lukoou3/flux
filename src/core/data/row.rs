use std::fmt::{Debug, Display, Formatter};
use std::sync::Arc;

use crate::core::data::Value;

pub type RowRef = Arc<dyn Row>;

pub trait Row: Debug + Display + Send + Sync {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn is_null(&self, index: usize) -> bool {
        self.get(index).is_null()
    }

    fn get(&self, index: usize) -> &Value;

    fn get_int(&self, index: usize) -> i32 {
        self.get(index).get_int()
    }

    fn get_long(&self, index: usize) -> i64 {
        self.get(index).get_long()
    }

    fn get_float(&self, index: usize) -> f32 {
        self.get(index).get_float()
    }

    fn get_double(&self, index: usize) -> f64 {
        self.get(index).get_double()
    }

    fn get_boolean(&self, index: usize) -> bool {
        self.get(index).get_boolean()
    }

    fn get_string(&self, index: usize) -> &str {
        self.get(index).get_string()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct GenericRow {
    values: Vec<Value>,
}

impl GenericRow {
    pub fn new(values: Vec<Value>) -> Self {
        Self { values }
    }

    pub fn new_with_size(size: usize) -> Self {
        Self {
            values: vec![Value::Null; size],
        }
    }

    pub fn values(&self) -> &[Value] {
        &self.values
    }

    pub fn into_values(self) -> Vec<Value> {
        self.values
    }

    pub fn fill_null(&mut self) {
        self.values.fill(Value::Null);
    }

    pub fn update(&mut self, index: usize, value: Value) {
        self.values[index] = value;
    }

    pub fn set_null_at(&mut self, index: usize) {
        self.update(index, Value::Null);
    }

    pub fn into_row_ref(self) -> RowRef {
        Arc::new(self)
    }
}

impl Row for GenericRow {
    fn len(&self) -> usize {
        self.values.len()
    }

    fn get(&self, index: usize) -> &Value {
        &self.values[index]
    }
}

impl Display for GenericRow {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "[")?;
        for (index, value) in self.values.iter().enumerate() {
            if index > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{value}")?;
        }
        write!(f, "]")
    }
}
