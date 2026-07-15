use crate::core::DataType;
use crate::core::expr::{Expr, Literal, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct GetStructField {
    child: Box<Expr>,
    ordinal: usize,
    data_type: DataType,
    field_name: String,
}

impl GetStructField {
    pub fn new(child: Expr, ordinal: usize) -> Result<Self> {
        let Some(DataType::Struct(fields)) = child.data_type() else {
            return Err(Error::message(format!("first arg requires struct type, not {:?}", child.data_type())));
        };
        let field = fields
            .get(ordinal)
            .ok_or_else(|| Error::message(format!("struct field ordinal {ordinal} is out of range")))?;
        let data_type = field.data_type.clone();
        let field_name = field.name.clone();
        Ok(Self {
            child: Box::new(child),
            ordinal,
            data_type,
            field_name,
        })
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        if args.len() != 2 {
            return Err(Error::message(format!("get_struct_field requires 2 arguments, found {}", args.len())));
        }
        let mut args = args.into_iter();
        let child = args
            .next()
            .ok_or_else(|| Error::message("get_struct_field requires child argument"))?;
        let ordinal = parse_ordinal(
            args.next()
                .ok_or_else(|| Error::message("get_struct_field requires ordinal argument"))?,
        )?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(child, ordinal)?)))
    }

    pub fn field_name(&self) -> &str {
        &self.field_name
    }
}

impl ScalarFunction for GetStructField {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "get_struct_field"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.child]
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        if args.len() != 1 {
            return Err(Error::message(format!(
                "get_struct_field requires 1 rewritten child, found {}",
                args.len()
            )));
        }
        let child = args
            .into_iter()
            .next()
            .ok_or_else(|| Error::message("get_struct_field requires child argument"))?;
        Ok(Box::new(Self::new(child, self.ordinal)?))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn check_input_data_types(&self) -> Result<()> {
        match self.child.data_type() {
            Some(DataType::Struct(fields)) if self.ordinal < fields.len() => Ok(()),
            Some(data_type) => Err(Error::message(format!("get_struct_field requires struct type, not {data_type}"))),
            None => Ok(()),
        }
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::GetStructField::new(
            physical_expr::create_physical_expr(&self.child)?,
            self.ordinal,
            self.data_type.clone(),
        )))
    }

    fn sql(&self) -> String {
        format!("{}.{}", self.child.sql(), self.field_name)
    }
}

#[derive(Clone, Debug)]
pub struct GetArrayItem {
    child: Box<Expr>,
    ordinal: Box<Expr>,
    data_type: DataType,
}

impl GetArrayItem {
    pub fn new(child: Expr, ordinal: Expr) -> Result<Self> {
        let Some(DataType::Array(element_type)) = child.data_type() else {
            return Err(Error::message(format!("first arg requires array type, not {:?}", child.data_type())));
        };
        let data_type = element_type.as_ref().clone();
        Ok(Self {
            child: Box::new(child),
            ordinal: Box::new(ordinal),
            data_type,
        })
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        if args.len() != 2 {
            return Err(Error::message(format!("get_array_item requires 2 arguments, found {}", args.len())));
        }
        let mut args = args.into_iter();
        let child = args
            .next()
            .ok_or_else(|| Error::message("get_array_item requires child argument"))?;
        let ordinal = args
            .next()
            .ok_or_else(|| Error::message("get_array_item requires ordinal argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(child, ordinal)?)))
    }
}

impl ScalarFunction for GetArrayItem {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "get_array_item"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.child, &self.ordinal]
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        if args.len() != 2 {
            return Err(Error::message(format!(
                "get_array_item requires 2 rewritten arguments, found {}",
                args.len()
            )));
        }
        let mut args = args.into_iter();
        let child = args
            .next()
            .ok_or_else(|| Error::message("get_array_item requires child argument"))?;
        let ordinal = args
            .next()
            .ok_or_else(|| Error::message("get_array_item requires ordinal argument"))?;
        Ok(Box::new(Self::new(child, ordinal)?))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn check_input_data_types(&self) -> Result<()> {
        match self.child.data_type() {
            Some(DataType::Array(_)) => {}
            Some(data_type) => {
                return Err(Error::message(format!("get_array_item requires array type, not {data_type}")));
            }
            None => return Ok(()),
        }

        match self.ordinal.data_type() {
            Some(DataType::Int) => Ok(()),
            Some(data_type) => Err(Error::message(format!("array index requires int type, not {data_type}"))),
            None => Ok(()),
        }
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::GetArrayItem::new(
            physical_expr::create_physical_expr(&self.child)?,
            physical_expr::create_physical_expr(&self.ordinal)?,
            self.data_type.clone(),
        )))
    }

    fn sql(&self) -> String {
        format!("{}[{}]", self.child.sql(), self.ordinal.sql())
    }
}

fn parse_ordinal(expr: Expr) -> Result<usize> {
    let Expr::Literal(Literal {
        value,
        data_type: DataType::Int,
    }) = expr
    else {
        return Err(Error::message("get_struct_field ordinal must be an int literal"));
    };
    usize::try_from(value.get_int()?).map_err(|_| Error::message("get_struct_field ordinal must be non-negative"))
}
