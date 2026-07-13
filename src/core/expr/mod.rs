use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU32, Ordering};

use itertools::Itertools;

use crate::core::tree_node::{Transformed, TreeNode, TreeNodeContainer, TreeNodeRecursion};
use crate::core::{DataType, Value};
use crate::error::{Error, Result};

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum Expr {
    UnresolvedAttribute(Vec<String>),
    UnresolvedStar(Vec<String>),
    UnresolvedAlias(Box<Expr>),
    UnresolvedExtractValue(UnresolvedExtractValue),
    BoundReference(BoundReference),
    AttributeReference(AttributeReference),
    Alias(Alias),
    Cast(Cast),
    Literal(Literal),
    UnresolvedFunction(UnresolvedFunction),
    UnresolvedGenerator(UnresolvedGenerator),
    Not(Box<Expr>),
    IsNull(Box<Expr>),
    IsNotNull(Box<Expr>),
    BinaryOperator(BinaryOperator),
    Like(Like),
    RLike(Like),
    In(In),
}

impl Expr {
    pub fn attr(name: impl Into<String>) -> Self {
        Self::attr_quoted(name)
    }

    pub fn attr_quoted(name: impl Into<String>) -> Self {
        Self::UnresolvedAttribute(vec![name.into()])
    }

    pub fn unresolved_function(name: impl Into<String>, arguments: Vec<Expr>) -> Self {
        Self::UnresolvedFunction(UnresolvedFunction {
            name: name.into(),
            arguments,
        })
    }

    pub fn alias(self, name: impl Into<String>) -> Self {
        Self::Alias(Alias::new(self, name))
    }

    pub fn cast(self, data_type: DataType) -> Self {
        Self::Cast(Cast::new(self, data_type))
    }

    pub fn binary(self, op: Operator, right: Expr) -> Self {
        binary_expr(self, op, right)
    }

    pub fn not(self) -> Self {
        Self::Not(Box::new(self))
    }

    pub fn is_null(self) -> Self {
        Self::IsNull(Box::new(self))
    }

    pub fn is_not_null(self) -> Self {
        Self::IsNotNull(Box::new(self))
    }

    pub fn like(self, pattern: Expr) -> Self {
        Self::Like(Like::new(Box::new(self), Box::new(pattern)))
    }

    pub fn rlike(self, pattern: Expr) -> Self {
        Self::RLike(Like::new(Box::new(self), Box::new(pattern)))
    }

    pub fn in_list(self, list: Vec<Expr>) -> Self {
        Self::In(In::new(Box::new(self), list))
    }

    pub fn col(ordinal: usize, data_type: DataType) -> Self {
        Self::BoundReference(BoundReference::new(ordinal, data_type))
    }

    pub fn lit(value: Value, data_type: DataType) -> Self {
        Self::Literal(Literal::new(value, Some(data_type)))
    }

    pub fn int_lit(value: i32) -> Self {
        Self::lit(Value::int(value), DataType::Int)
    }

    pub fn long_lit(value: i64) -> Self {
        Self::lit(Value::long(value), DataType::Long)
    }

    pub fn float_lit(value: f32) -> Self {
        Self::lit(Value::float(value), DataType::Float)
    }

    pub fn double_lit(value: f64) -> Self {
        Self::lit(Value::double(value), DataType::Double)
    }

    pub fn boolean_lit(value: bool) -> Self {
        Self::lit(Value::boolean(value), DataType::Boolean)
    }

    pub fn string_lit(value: impl Into<arcstr::ArcStr>) -> Self {
        Self::lit(Value::string(value), DataType::String)
    }

    pub fn null_lit() -> Self {
        Self::Literal(Literal::null())
    }

    pub fn and(self, right: Expr) -> Self {
        self.binary(Operator::And, right)
    }

    pub fn or(self, right: Expr) -> Self {
        self.binary(Operator::Or, right)
    }

    pub fn eq(self, right: Expr) -> Self {
        self.binary(Operator::Eq, right)
    }

    pub fn gt(self, right: Expr) -> Self {
        self.binary(Operator::Gt, right)
    }

    pub fn ge(self, right: Expr) -> Self {
        self.binary(Operator::GtEq, right)
    }

    pub fn lt(self, right: Expr) -> Self {
        self.binary(Operator::Lt, right)
    }

    pub fn le(self, right: Expr) -> Self {
        self.binary(Operator::LtEq, right)
    }

    pub fn children(&self) -> Vec<&Expr> {
        match self {
            Expr::UnresolvedAttribute(_)
            | Expr::UnresolvedStar(_)
            | Expr::BoundReference(_)
            | Expr::AttributeReference(_)
            | Expr::Literal(_) => Vec::new(),
            Expr::UnresolvedAlias(child)
            | Expr::Cast(Cast { child, .. })
            | Expr::Not(child)
            | Expr::IsNull(child)
            | Expr::IsNotNull(child)
            | Expr::Alias(Alias { child, .. }) => vec![child],
            Expr::UnresolvedExtractValue(UnresolvedExtractValue { child, extraction }) => {
                vec![child, extraction]
            }
            Expr::BinaryOperator(BinaryOperator { left, right, .. }) => vec![left, right],
            Expr::Like(Like { expr, pattern }) | Expr::RLike(Like { expr, pattern }) => {
                vec![expr, pattern]
            }
            Expr::In(In { value, list }) => std::iter::once(value.as_ref()).chain(list).collect(),
            Expr::UnresolvedFunction(UnresolvedFunction { arguments, .. })
            | Expr::UnresolvedGenerator(UnresolvedGenerator { arguments, .. }) => arguments.iter().collect(),
        }
    }

    pub fn resolved(&self) -> bool {
        match self {
            Expr::UnresolvedAttribute(_)
            | Expr::UnresolvedStar(_)
            | Expr::UnresolvedAlias(_)
            | Expr::UnresolvedExtractValue(_)
            | Expr::UnresolvedFunction(_)
            | Expr::UnresolvedGenerator(_) => false,
            _ => self.children_resolved(),
        }
    }

    pub fn children_resolved(&self) -> bool {
        self.children().iter().all(|child| child.resolved())
    }

    pub fn foldable(&self) -> bool {
        match self {
            Expr::Literal(_) => true,
            Expr::UnresolvedAttribute(_)
            | Expr::UnresolvedStar(_)
            | Expr::UnresolvedAlias(_)
            | Expr::UnresolvedExtractValue(_)
            | Expr::UnresolvedFunction(_)
            | Expr::UnresolvedGenerator(_)
            | Expr::BoundReference(_)
            | Expr::AttributeReference(_)
            | Expr::Alias(_) => false,
            _ => self.children().iter().all(|child| child.foldable()),
        }
    }

    pub fn data_type(&self) -> Option<&DataType> {
        match self {
            Expr::BoundReference(bound) => Some(&bound.data_type),
            Expr::AttributeReference(attribute) => Some(&attribute.data_type),
            Expr::Alias(alias) => alias.child.data_type(),
            Expr::Cast(cast) => Some(&cast.data_type),
            Expr::Literal(literal) => literal.data_type.as_ref(),
            Expr::Not(_) | Expr::IsNull(_) | Expr::IsNotNull(_) | Expr::Like(_) | Expr::RLike(_) | Expr::In(_) => {
                Some(&DataType::Boolean)
            }
            Expr::BinaryOperator(BinaryOperator { left, op, .. }) => match op {
                Operator::Plus
                | Operator::Minus
                | Operator::Multiply
                | Operator::Divide
                | Operator::Modulo
                | Operator::BitAnd
                | Operator::BitOr
                | Operator::BitXor
                | Operator::BitShiftLeft
                | Operator::BitShiftRight
                | Operator::BitShiftRightUnsigned => left.data_type(),
                Operator::Eq
                | Operator::NotEq
                | Operator::Lt
                | Operator::LtEq
                | Operator::Gt
                | Operator::GtEq
                | Operator::And
                | Operator::Or => Some(&DataType::Boolean),
            },
            Expr::UnresolvedAttribute(_)
            | Expr::UnresolvedStar(_)
            | Expr::UnresolvedAlias(_)
            | Expr::UnresolvedExtractValue(_)
            | Expr::UnresolvedFunction(_)
            | Expr::UnresolvedGenerator(_) => None,
        }
    }

    pub fn to_attribute(&self) -> Result<AttributeReference> {
        match self {
            Expr::Alias(Alias { child, name, expr_id }) => child
                .data_type()
                .cloned()
                .map(|data_type| AttributeReference::new_with_expr_id(name, data_type, *expr_id))
                .ok_or_else(|| Error::message(format!("cannot infer data type for alias {self:?}"))),
            Expr::AttributeReference(attribute) => Ok(attribute.clone()),
            _ => Err(Error::message(format!("cannot convert expression to attribute: {self:?}"))),
        }
    }

    pub fn sql(&self) -> String {
        match self {
            Expr::UnresolvedAttribute(name_parts) => name_parts.iter().join("."),
            Expr::UnresolvedStar(target) if target.is_empty() => "*".to_string(),
            Expr::UnresolvedStar(target) => format!("{}.*", target.iter().join(".")),
            Expr::UnresolvedAlias(child) => format!("UnresolvedAlias({})", child.sql()),
            Expr::UnresolvedExtractValue(UnresolvedExtractValue { child, extraction }) => {
                format!("{}[{}]", child.sql(), extraction.sql())
            }
            Expr::BoundReference(BoundReference { ordinal, data_type }) => {
                format!("input[{ordinal}, {data_type}]")
            }
            Expr::AttributeReference(AttributeReference { name, .. }) => quote_identifier(name),
            Expr::Alias(Alias { child, name, .. }) => {
                format!("{} as {}", child.sql(), quote_identifier(name))
            }
            Expr::Cast(Cast { child, data_type }) => format!("cast({} as {data_type})", child.sql()),
            Expr::Literal(literal) => literal.sql(),
            Expr::UnresolvedFunction(UnresolvedFunction { name, arguments })
            | Expr::UnresolvedGenerator(UnresolvedGenerator { name, arguments }) => {
                format!("{}({})", name, arguments.iter().map(Expr::sql).join(", "))
            }
            Expr::Not(child) => format!("not {}", child.sql()),
            Expr::IsNull(child) => format!("{} is null", child.sql()),
            Expr::IsNotNull(child) => format!("{} is not null", child.sql()),
            Expr::BinaryOperator(BinaryOperator { left, op, right }) => {
                format!("({} {} {})", left.sql(), op.sql_operator(), right.sql())
            }
            Expr::Like(Like { expr, pattern }) => format!("{} like {}", expr.sql(), pattern.sql()),
            Expr::RLike(Like { expr, pattern }) => {
                format!("{} rlike {}", expr.sql(), pattern.sql())
            }
            Expr::In(In { value, list }) => {
                format!("{} in ({})", value.sql(), list.iter().map(Expr::sql).join(", "))
            }
        }
    }
}

impl TreeNode for Expr {
    fn apply_children<'n, F: FnMut(&'n Self) -> Result<TreeNodeRecursion>>(&'n self, mut f: F) -> Result<TreeNodeRecursion> {
        for child in self.children() {
            if f(child)? == TreeNodeRecursion::Stop {
                return Ok(TreeNodeRecursion::Stop);
            }
        }
        Ok(TreeNodeRecursion::Continue)
    }

    fn map_children<F: FnMut(Self) -> Result<Transformed<Self>>>(self, mut f: F) -> Result<Transformed<Self>> {
        Ok(match self {
            Expr::UnresolvedAttribute(_)
            | Expr::UnresolvedStar(_)
            | Expr::BoundReference(_)
            | Expr::AttributeReference(_)
            | Expr::Literal(_) => Transformed::no(self),
            Expr::UnresolvedAlias(child) => f(*child)?.update_data(|child| Expr::UnresolvedAlias(Box::new(child))),
            Expr::UnresolvedExtractValue(UnresolvedExtractValue { child, extraction }) => (child, extraction)
                .map_elements(f)?
                .update_data(|(child, extraction)| Expr::UnresolvedExtractValue(UnresolvedExtractValue::new(child, extraction))),
            Expr::Alias(Alias { child, name, expr_id }) => {
                f(*child)?.update_data(|child| Expr::Alias(Alias::new_with_expr_id(child, name, expr_id)))
            }
            Expr::Cast(Cast { child, data_type }) => f(*child)?.update_data(|child| Expr::Cast(Cast::new(child, data_type))),
            Expr::Not(child) => f(*child)?.update_data(Expr::not),
            Expr::IsNull(child) => f(*child)?.update_data(Expr::is_null),
            Expr::IsNotNull(child) => f(*child)?.update_data(Expr::is_not_null),
            Expr::BinaryOperator(BinaryOperator { left, op, right }) => (left, right)
                .map_elements(f)?
                .update_data(|(left, right)| Expr::BinaryOperator(BinaryOperator::new(left, op, right))),
            Expr::Like(Like { expr, pattern }) => (expr, pattern)
                .map_elements(f)?
                .update_data(|(expr, pattern)| Expr::Like(Like::new(expr, pattern))),
            Expr::RLike(Like { expr, pattern }) => (expr, pattern)
                .map_elements(f)?
                .update_data(|(expr, pattern)| Expr::RLike(Like::new(expr, pattern))),
            Expr::In(In { value, list }) => (value, list)
                .map_elements(f)?
                .update_data(|(value, list)| Expr::In(In::new(value, list))),
            Expr::UnresolvedFunction(UnresolvedFunction { name, arguments }) => arguments
                .map_elements(f)?
                .update_data(|arguments| Expr::UnresolvedFunction(UnresolvedFunction { name, arguments })),
            Expr::UnresolvedGenerator(UnresolvedGenerator { name, arguments }) => arguments
                .map_elements(f)?
                .update_data(|arguments| Expr::UnresolvedGenerator(UnresolvedGenerator { name, arguments })),
        })
    }
}

impl<'a> TreeNodeContainer<'a, Self> for Expr {
    fn apply_elements<F: FnMut(&'a Self) -> Result<TreeNodeRecursion>>(&'a self, mut f: F) -> Result<TreeNodeRecursion> {
        f(self)
    }

    fn map_elements<F: FnMut(Self) -> Result<Transformed<Self>>>(self, mut f: F) -> Result<Transformed<Self>> {
        f(self)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct UnresolvedExtractValue {
    pub child: Box<Expr>,
    pub extraction: Box<Expr>,
}

impl UnresolvedExtractValue {
    pub fn new(child: Box<Expr>, extraction: Box<Expr>) -> Self {
        Self { child, extraction }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct BoundReference {
    pub ordinal: usize,
    pub data_type: DataType,
}

impl BoundReference {
    pub fn new(ordinal: usize, data_type: DataType) -> Self {
        Self { ordinal, data_type }
    }

    pub fn bind_reference(expr: Expr, input: Vec<AttributeReference>) -> Result<Expr> {
        let expr_id_to_ordinal: HashMap<u32, usize> = input
            .iter()
            .enumerate()
            .map(|(index, attribute)| (attribute.expr_id, index))
            .collect();
        expr.transform_up(|expr| {
            if let Expr::AttributeReference(AttributeReference { data_type, expr_id, .. }) = &expr {
                let ordinal = expr_id_to_ordinal
                    .get(expr_id)
                    .ok_or_else(|| Error::message(format!("attribute not found in input: {expr:?}")))?;
                Ok(Transformed::yes(Expr::BoundReference(BoundReference::new(*ordinal, data_type.clone()))))
            } else {
                Ok(Transformed::no(expr))
            }
        })
        .map(|transformed| transformed.data)
    }

    pub fn bind_references(exprs: Vec<Expr>, input: Vec<AttributeReference>) -> Result<Vec<Expr>> {
        exprs
            .into_iter()
            .map(|expr| Self::bind_reference(expr, input.clone()))
            .collect()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Alias {
    pub child: Box<Expr>,
    pub name: String,
    pub expr_id: u32,
}

impl Alias {
    pub fn new(expr: Expr, name: impl Into<String>) -> Self {
        Self {
            child: Box::new(expr),
            name: name.into(),
            expr_id: ExprIdGenerator::get_next_expr_id(),
        }
    }

    pub fn new_with_expr_id(expr: Expr, name: impl Into<String>, expr_id: u32) -> Self {
        Self {
            child: Box::new(expr),
            name: name.into(),
            expr_id,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Cast {
    pub child: Box<Expr>,
    pub data_type: DataType,
}

impl Cast {
    pub fn new(expr: Expr, data_type: DataType) -> Self {
        Self {
            child: Box::new(expr),
            data_type,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct AttributeReference {
    pub name: String,
    pub data_type: DataType,
    pub expr_id: u32,
    pub qualifier: Vec<String>,
}

impl AttributeReference {
    pub fn new(name: impl Into<String>, data_type: DataType) -> Self {
        Self {
            name: name.into(),
            data_type,
            expr_id: ExprIdGenerator::get_next_expr_id(),
            qualifier: Vec::new(),
        }
    }

    pub fn new_with_expr_id(name: impl Into<String>, data_type: DataType, expr_id: u32) -> Self {
        Self {
            name: name.into(),
            data_type,
            expr_id,
            qualifier: Vec::new(),
        }
    }

    pub fn with_expr_id(&self, expr_id: u32) -> Self {
        Self {
            name: self.name.clone(),
            data_type: self.data_type.clone(),
            expr_id,
            qualifier: self.qualifier.clone(),
        }
    }

    pub fn with_name(&self, name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            data_type: self.data_type.clone(),
            expr_id: self.expr_id,
            qualifier: self.qualifier.clone(),
        }
    }

    pub fn with_qualifier(&self, qualifier: Vec<String>) -> Self {
        Self {
            name: self.name.clone(),
            data_type: self.data_type.clone(),
            expr_id: self.expr_id,
            qualifier,
        }
    }

    pub fn new_instance(&self) -> Self {
        Self {
            name: self.name.clone(),
            data_type: self.data_type.clone(),
            expr_id: ExprIdGenerator::get_next_expr_id(),
            qualifier: self.qualifier.clone(),
        }
    }
}

struct ExprIdGenerator;

impl ExprIdGenerator {
    fn get_next_expr_id() -> u32 {
        static COUNTER: AtomicU32 = AtomicU32::new(1);
        COUNTER.fetch_add(1, Ordering::SeqCst)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Literal {
    pub value: Value,
    pub data_type: Option<DataType>,
}

impl Literal {
    pub fn new(value: Value, data_type: Option<DataType>) -> Self {
        Self { value, data_type }
    }

    pub fn null() -> Self {
        Self::new(Value::Null, None)
    }

    pub fn sql(&self) -> String {
        match (&self.value, &self.data_type) {
            (Value::Null, _) => "null".to_string(),
            (Value::String(value), _) => {
                format!("'{}'", value.as_str().replace('\\', "\\\\").replace('\'', "\\'"))
            }
            (Value::Long(value), _) => format!("{value}L"),
            (value, _) => value.to_string(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct UnresolvedFunction {
    pub name: String,
    pub arguments: Vec<Expr>,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct UnresolvedGenerator {
    pub name: String,
    pub arguments: Vec<Expr>,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct BinaryOperator {
    pub left: Box<Expr>,
    pub op: Operator,
    pub right: Box<Expr>,
}

impl BinaryOperator {
    pub fn new(left: Box<Expr>, op: Operator, right: Box<Expr>) -> Self {
        Self { left, op, right }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Operator {
    Plus,
    Minus,
    Multiply,
    Divide,
    Modulo,
    BitAnd,
    BitOr,
    BitXor,
    BitShiftLeft,
    BitShiftRight,
    BitShiftRightUnsigned,
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    And,
    Or,
}

impl Operator {
    pub fn sql_operator(self) -> &'static str {
        match self {
            Operator::Plus => "+",
            Operator::Minus => "-",
            Operator::Multiply => "*",
            Operator::Divide => "/",
            Operator::Modulo => "%",
            Operator::BitAnd => "&",
            Operator::BitOr => "|",
            Operator::BitXor => "^",
            Operator::BitShiftLeft => "<<",
            Operator::BitShiftRight => ">>",
            Operator::BitShiftRightUnsigned => ">>>",
            Operator::Eq => "=",
            Operator::NotEq => "<>",
            Operator::Lt => "<",
            Operator::LtEq => "<=",
            Operator::Gt => ">",
            Operator::GtEq => ">=",
            Operator::And => "and",
            Operator::Or => "or",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Like {
    pub expr: Box<Expr>,
    pub pattern: Box<Expr>,
}

impl Like {
    pub fn new(expr: Box<Expr>, pattern: Box<Expr>) -> Self {
        Self { expr, pattern }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct In {
    pub value: Box<Expr>,
    pub list: Vec<Expr>,
}

impl In {
    pub fn new(value: Box<Expr>, list: Vec<Expr>) -> Self {
        Self { value, list }
    }
}

pub fn binary_expr(left: Expr, op: Operator, right: Expr) -> Expr {
    Expr::BinaryOperator(BinaryOperator::new(Box::new(left), op, Box::new(right)))
}

fn quote_identifier(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

impl PartialOrd for Operator {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some((*self as u8).cmp(&(*other as u8)))
    }
}

impl Hash for ExprIdGenerator {
    fn hash<H: Hasher>(&self, _state: &mut H) {}
}
