use std::fmt::{Debug, Display, Formatter};
use std::sync::Arc;

use crate::core::data::Value;
use crate::error::{Error, Result};

pub type RowRef = Arc<dyn Row + Send + Sync>;

pub enum RowView<'a> {
    Borrowed(&'a dyn Row),
    Shared(RowRef),
}

impl<'a> RowView<'a> {
    pub fn borrowed(row: &'a dyn Row) -> Self {
        Self::Borrowed(row)
    }

    pub fn shared(row: RowRef) -> Self {
        Self::Shared(row)
    }

    pub fn as_row(&self) -> &dyn Row {
        match self {
            RowView::Borrowed(row) => *row,
            RowView::Shared(row) => row.as_ref(),
        }
    }

    pub fn into_row_ref(self) -> RowRef {
        match self {
            RowView::Borrowed(row) => GenericRow::from_row(row).into_row_ref(),
            RowView::Shared(row) => row,
        }
    }
}

pub trait Row: Debug + Display {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn is_null(&self, index: usize) -> bool {
        self.get(index).is_null()
    }

    fn get(&self, index: usize) -> &Value;

    fn get_value(&self, index: usize) -> Result<&Value> {
        if index >= self.len() {
            Err(Error::message(format!("row index {index} out of length {}", self.len())))
        } else {
            Ok(self.get(index))
        }
    }

    fn get_int(&self, index: usize) -> Result<i32> {
        self.get_value(index)?.get_int()
    }

    fn get_long(&self, index: usize) -> Result<i64> {
        self.get_value(index)?.get_long()
    }

    fn get_float(&self, index: usize) -> Result<f32> {
        self.get_value(index)?.get_float()
    }

    fn get_double(&self, index: usize) -> Result<f64> {
        self.get_value(index)?.get_double()
    }

    fn get_boolean(&self, index: usize) -> Result<bool> {
        self.get_value(index)?.get_boolean()
    }

    fn get_string(&self, index: usize) -> Result<&str> {
        self.get_value(index)?.get_string()
    }

    fn get_binary(&self, index: usize) -> Result<&[u8]> {
        self.get_value(index)?.get_binary()
    }

    fn get_array(&self, index: usize) -> Result<&[Value]> {
        self.get_value(index)?.get_array()
    }

    fn get_struct(&self, index: usize) -> Result<&dyn Row> {
        self.get_value(index)?.get_struct()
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

    pub fn from_row(row: &dyn Row) -> Self {
        Self::new((0..row.len()).map(|index| row.get(index).clone()).collect())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::JoinedRow;

    #[test]
    fn materialize_borrowed_joined_row() {
        let left = GenericRow::new(vec![Value::int(1), Value::string("left")]);
        let right = GenericRow::new(vec![Value::boolean(true)]);
        let joined = JoinedRow::new(&left, &right);

        let row_ref = RowView::borrowed(&joined).into_row_ref();

        assert_eq!(row_ref.len(), 3);
        assert_eq!(row_ref.get_int(0).unwrap(), 1);
        assert_eq!(row_ref.get_string(1).unwrap(), "left");
        assert!(row_ref.get_boolean(2).unwrap());
    }
}
