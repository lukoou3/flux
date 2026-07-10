use std::fmt::{Display, Formatter};

use crate::core::data::{Row, RowRef, Value};

#[derive(Clone, Debug)]
pub struct JoinedRow {
    left: RowRef,
    right: RowRef,
}

impl JoinedRow {
    pub fn new(left: RowRef, right: RowRef) -> Self {
        Self { left, right }
    }

    pub fn left(&self) -> &RowRef {
        &self.left
    }

    pub fn right(&self) -> &RowRef {
        &self.right
    }

    pub fn into_row_ref(self) -> RowRef {
        std::sync::Arc::new(self)
    }
}

impl Row for JoinedRow {
    fn len(&self) -> usize {
        self.left.len() + self.right.len()
    }

    fn get(&self, index: usize) -> &Value {
        if index < self.left.len() {
            self.left.get(index)
        } else {
            self.right.get(index - self.left.len())
        }
    }
}

impl Display for JoinedRow {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "[")?;
        for index in 0..self.len() {
            if index > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{}", self.get(index))?;
        }
        write!(f, "]")
    }
}
