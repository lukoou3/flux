use itertools::Itertools;
use pest::Parser;
use pest::iterators::{Pair, Pairs};
use pest_derive::Parser;
use std::sync::Arc;

use crate::core::expr::{BitwiseNot, CaseWhen, Expr, Operator, UnaryMinus, UnresolvedExtractValue, UnresolvedGenerator};
use crate::core::logical_plan::{Filter, Generate, Join, JoinType, LogicalPlan, Project, SubqueryAlias};
use crate::core::{DataType, Field};
use crate::error::{Error, Result};

#[derive(Parser)]
#[grammar = "sql/parser.pest"]
struct FluxSqlParser;

#[derive(Debug)]
enum Ast {
    Expr(Expr),
    Plan(LogicalPlan),
    Projects(Vec<Expr>),
}

pub fn parse_expr(sql: &str) -> Result<Expr> {
    let pair = FluxSqlParser::parse(Rule::single_expression, sql)
        .map_err(|err| Error::message(err.to_string()))?
        .next()
        .ok_or_else(|| Error::message("empty expression"))?;
    match parse_ast(pair)? {
        Ast::Expr(expr) => Ok(expr),
        ast => Err(Error::message(format!("expected expression, got {ast:?}"))),
    }
}

pub fn parse_query(sql: &str) -> Result<LogicalPlan> {
    let pair = FluxSqlParser::parse(Rule::single_query, sql)
        .map_err(|err| Error::message(err.to_string()))?
        .next()
        .ok_or_else(|| Error::message("empty query"))?;
    match parse_ast(pair)? {
        Ast::Plan(plan) => Ok(plan),
        ast => Err(Error::message(format!("expected query, got {ast:?}"))),
    }
}

pub fn parse_data_type(sql: &str) -> Result<DataType> {
    let pair = FluxSqlParser::parse(Rule::single_data_type, sql)
        .map_err(|err| Error::message(err.to_string()))?
        .next()
        .ok_or_else(|| Error::message("empty data type"))?;
    parse_data_type_pair(pair)
}

pub fn parse_table_schema(sql: &str) -> Result<Vec<Field>> {
    let pair = FluxSqlParser::parse(Rule::single_table_schema, sql)
        .map_err(|err| Error::message(err.to_string()))?
        .next()
        .ok_or_else(|| Error::message("empty table schema"))?;
    parse_table_schema_pair(pair)
}

fn parse_ast(mut pair: Pair<Rule>) -> Result<Ast> {
    loop {
        match pair.as_rule() {
            Rule::single_query | Rule::single_expression => pair = only_child(pair, "single SQL root")?,
            Rule::query_primary => return parse_query_primary(pair),
            Rule::named_expression_seq => return parse_named_expression_seq(pair).map(Ast::Projects),
            Rule::relation => return parse_relation(pair).map(Ast::Plan),
            Rule::relation_primary => return parse_relation_primary(pair).map(Ast::Plan),
            Rule::table_name_relation => return parse_table_name_relation(pair).map(Ast::Plan),
            Rule::function_call => return parse_function_call(pair).map(Ast::Expr),
            Rule::constant => return parse_constant(pair).map(Ast::Expr),
            Rule::star => return parse_star(pair).map(Ast::Expr),
            Rule::column_reference => return parse_column_reference(pair).map(Ast::Expr),
            Rule::cast => return parse_cast(pair).map(Ast::Expr),
            Rule::searched_case => return parse_searched_case(pair).map(Ast::Expr),
            Rule::simple_case => return parse_simple_case(pair).map(Ast::Expr),
            Rule::logical_not_expression => return parse_logical_not_expression(pair),
            Rule::predicate_expression => return parse_predicate_expression(pair).map(Ast::Expr),
            Rule::logical_and_expression => return parse_logical_chain(pair, Operator::And),
            Rule::logical_or_expression => return parse_logical_chain(pair, Operator::Or),
            Rule::add_sub_expression
            | Rule::mul_div_expression
            | Rule::bit_shift_expression
            | Rule::bit_and_expression
            | Rule::bit_xor_expression
            | Rule::bit_or_expression => return parse_binary_chain(pair).map(Ast::Expr),
            Rule::comparison_expression => return parse_comparison_expression(pair).map(Ast::Expr),
            Rule::unary_expression => return parse_unary_expression(pair),
            Rule::primary_expression => return parse_primary_expression(pair),
            _ => {
                let mut pairs = pair.into_inner();
                if pairs.len() == 1 {
                    pair = pairs.next().ok_or_else(|| Error::message("expected child parser node"))?;
                } else {
                    return Err(Error::message(format!(
                        "expected single child but found {}: {}",
                        pairs.len(),
                        pairs.map(|pair| pair.as_str()).join(", ")
                    )));
                }
            }
        }
    }
}

fn parse_query_primary(pair: Pair<Rule>) -> Result<Ast> {
    let mut project_list = Vec::new();
    let mut child = LogicalPlan::OneRowRelation;
    let mut filter = None;
    let mut lateral_view = None;

    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::select_clause => match parse_ast(item)? {
                Ast::Projects(projects) => project_list = projects,
                ast => return Err(Error::message(format!("expected projects, got {ast:?}"))),
            },
            Rule::from_clause => {
                let relation = only_child(item, "from clause")?;
                match parse_ast(relation)? {
                    Ast::Plan(plan) => child = plan,
                    ast => return Err(Error::message(format!("expected relation, got {ast:?}"))),
                }
            }
            Rule::where_clause => {
                filter = Some(parse_expression(item)?);
            }
            Rule::lateral_view => {
                lateral_view = Some(parse_lateral_view(item)?);
            }
            _ => {}
        }
    }

    if let Some(mut generate) = lateral_view {
        generate.child = Arc::new(child);
        child = LogicalPlan::Generate(generate);
    }

    if let Some(condition) = filter {
        child = LogicalPlan::Filter(Filter {
            condition,
            child: Arc::new(child),
        });
    }

    Ok(Ast::Plan(LogicalPlan::Project(Project {
        project_list,
        child: Arc::new(child),
    })))
}

fn parse_lateral_view(pair: Pair<Rule>) -> Result<Generate> {
    let mut pairs = pair.into_inner();
    let first = next_pair(&mut pairs, "lateral view generator")?;
    let outer = first.as_rule() == Rule::OUTER;
    let name_pair = if outer {
        next_pair(&mut pairs, "lateral view generator name")?
    } else {
        first
    };
    let name = parse_identifier(name_pair)?.to_string();
    let args_pair = next_pair(&mut pairs, "lateral view function arguments")?;
    let arguments = args_pair.into_inner().map(parse_expression).collect::<Result<Vec<_>>>()?;
    let table_name = parse_identifier(next_pair(&mut pairs, "lateral view table alias")?)?.to_string();
    let generator_output = pairs
        .map(|pair| parse_identifier(pair).map(|name| Expr::attr_quoted(name.to_string())))
        .collect::<Result<Vec<_>>>()?;

    Ok(Generate::new(
        Expr::UnresolvedGenerator(UnresolvedGenerator { name, arguments }),
        Vec::new(),
        outer,
        Some(table_name),
        generator_output,
        Arc::new(LogicalPlan::UnresolvedRelation(String::new())),
    ))
}

fn parse_table_name_relation(pair: Pair<Rule>) -> Result<LogicalPlan> {
    let mut pairs = pair.into_inner();
    let name = parse_identifier(next_pair(&mut pairs, "table name")?)?.to_string();
    let alias = pairs.next().map(parse_table_alias).transpose()?;
    let relation = LogicalPlan::UnresolvedRelation(name);
    Ok(match alias {
        Some(alias) => LogicalPlan::SubqueryAlias(SubqueryAlias::new(alias, Arc::new(relation))),
        None => relation,
    })
}

fn parse_relation(pair: Pair<Rule>) -> Result<LogicalPlan> {
    let mut pairs = pair.into_inner();
    let mut left = parse_relation_primary(next_pair(&mut pairs, "relation primary")?)?;
    for join_pair in pairs {
        let join = parse_join_relation(join_pair)?;
        left = LogicalPlan::Join(Join::new(Arc::new(left), Arc::new(join.right), join.join_type, join.condition));
    }
    Ok(left)
}

fn parse_relation_primary(pair: Pair<Rule>) -> Result<LogicalPlan> {
    match parse_ast(only_child(pair, "relation primary")?)? {
        Ast::Plan(plan) => Ok(plan),
        ast => Err(Error::message(format!("expected relation primary plan, got {ast:?}"))),
    }
}

struct ParsedJoin {
    right: LogicalPlan,
    join_type: JoinType,
    condition: Option<Expr>,
}

fn parse_join_relation(pair: Pair<Rule>) -> Result<ParsedJoin> {
    let mut join_type = JoinType::Inner;
    let mut right = None;
    let mut condition = None;

    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::join_type => join_type = parse_join_type(item)?,
            Rule::relation_primary => right = Some(parse_relation_primary(item)?),
            Rule::join_criteria => {
                condition = Some(parse_expression(only_child(item, "join criteria")?)?);
            }
            _ => {}
        }
    }

    let right = right.ok_or_else(|| Error::message("join relation is missing right relation"))?;
    Ok(ParsedJoin {
        right,
        join_type,
        condition,
    })
}

fn parse_join_type(pair: Pair<Rule>) -> Result<JoinType> {
    let text = pair.as_str().to_ascii_lowercase();
    if text.starts_with("left") {
        Ok(JoinType::LeftOuter)
    } else if text.starts_with("inner") {
        Ok(JoinType::Inner)
    } else {
        Err(Error::message(format!("unsupported join type '{}'", pair.as_str())))
    }
}

fn parse_table_alias(pair: Pair<Rule>) -> Result<String> {
    parse_identifier(only_child(pair, "table alias")?).map(ToString::to_string)
}

fn parse_named_expression_seq(pair: Pair<Rule>) -> Result<Vec<Expr>> {
    let mut expressions = Vec::new();
    for named_expr in pair.into_inner() {
        let pairs = named_expr.into_inner().collect::<Vec<_>>();
        if pairs.len() == 1 {
            let expr = parse_expression(pairs[0].clone())?;
            expressions.push(match expr {
                Expr::Alias(_) | Expr::AttributeReference(_) | Expr::UnresolvedAttribute(_) | Expr::UnresolvedStar(_) => expr,
                expr => Expr::UnresolvedAlias(Box::new(expr)),
            });
        } else {
            let expr = parse_expression(pairs[0].clone())?;
            let alias = parse_identifier(
                pairs
                    .last()
                    .cloned()
                    .ok_or_else(|| Error::message("named expression alias is missing"))?,
            )?;
            expressions.push(expr.alias(alias));
        }
    }
    Ok(expressions)
}

fn parse_expression(pair: Pair<Rule>) -> Result<Expr> {
    match parse_ast(pair)? {
        Ast::Expr(expr) => Ok(expr),
        ast => Err(Error::message(format!("expected expression, got {ast:?}"))),
    }
}

fn parse_logical_not_expression(pair: Pair<Rule>) -> Result<Ast> {
    let pairs = pair.into_inner().collect::<Vec<_>>();
    let expr = parse_expression(
        pairs
            .last()
            .cloned()
            .ok_or_else(|| Error::message("NOT expression is missing child"))?,
    )?;
    if pairs.len() == 2 {
        Ok(Ast::Expr(expr.not()))
    } else {
        Ok(Ast::Expr(expr))
    }
}

fn parse_logical_chain(pair: Pair<Rule>, op: Operator) -> Result<Ast> {
    let mut pairs = pair.into_inner();
    let mut expr = parse_expression(next_pair(&mut pairs, "left expression")?)?;
    for next in pairs {
        expr = expr.binary(op.clone(), parse_expression(next)?);
    }
    Ok(Ast::Expr(expr))
}

fn parse_predicate_expression(pair: Pair<Rule>) -> Result<Expr> {
    let mut pairs = pair.into_inner();
    let expr = parse_expression(next_pair(&mut pairs, "predicate expression")?)?;
    let Some(predicate) = pairs.next() else {
        return Ok(expr);
    };

    let predicate = only_child(predicate, "predicate")?;
    match predicate.as_rule() {
        Rule::predicate_null => {
            if predicate.into_inner().next().is_some() {
                Ok(expr.is_not_null())
            } else {
                Ok(expr.is_null())
            }
        }
        Rule::predicate_in => parse_predicate_in(expr, predicate),
        _ => Err(Error::message(format!("unsupported predicate {:?}", predicate.as_rule()))),
    }
}

fn parse_predicate_in(value: Expr, predicate: Pair<Rule>) -> Result<Expr> {
    let mut negated = false;
    let mut list = Vec::new();
    for item in predicate.into_inner() {
        match item.as_rule() {
            Rule::NOT => negated = true,
            _ => list.push(parse_expression(item)?),
        }
    }
    let expr = value.in_list(list);
    Ok(if negated { expr.not() } else { expr })
}

fn parse_comparison_expression(pair: Pair<Rule>) -> Result<Expr> {
    let mut pairs = pair.into_inner();
    let left = parse_expression(next_pair(&mut pairs, "left comparison expression")?)?;
    let Some(op_pair) = pairs.next() else {
        return Ok(left);
    };
    let op = parse_comparison_operator(only_child(op_pair, "comparison operator")?)?;
    let right = parse_expression(next_pair(&mut pairs, "right comparison expression")?)?;
    Ok(left.binary(op, right))
}

fn parse_binary_chain(pair: Pair<Rule>) -> Result<Expr> {
    let mut pairs = pair.into_inner();
    let mut expr = parse_expression(next_pair(&mut pairs, "left binary expression")?)?;
    while let Some(op_pair) = pairs.next() {
        let right = parse_expression(next_pair(&mut pairs, "right binary expression")?)?;
        expr = expr.binary(parse_binary_operator(op_pair)?, right);
    }
    Ok(expr)
}

fn parse_unary_expression(pair: Pair<Rule>) -> Result<Ast> {
    let mut pairs = pair.into_inner();
    if pairs.len() == 1 {
        return Ok(Ast::Expr(parse_expression(next_pair(&mut pairs, "unary expression")?)?));
    }

    let op = next_pair(&mut pairs, "unary operator")?;
    let expr = parse_expression(next_pair(&mut pairs, "unary expression")?)?;
    match op.as_rule() {
        Rule::PLUS => Ok(Ast::Expr(expr)),
        Rule::MINUS => Ok(Ast::Expr(Expr::ScalarFunction(Box::new(UnaryMinus::new(expr))))),
        Rule::TILDE => Ok(Ast::Expr(Expr::ScalarFunction(Box::new(BitwiseNot::new(expr))))),
        _ => Err(Error::message(format!("unsupported unary operator {:?}", op.as_rule()))),
    }
}

fn parse_primary_expression(pair: Pair<Rule>) -> Result<Ast> {
    let mut pairs = pair.into_inner();
    let mut expr = parse_expression(next_pair(&mut pairs, "primary expression")?)?;
    for part in pairs {
        let part = if matches!(part.as_rule(), Rule::primary_suffix) {
            only_child(part, "primary suffix")?
        } else {
            part
        };
        match part.as_rule() {
            Rule::dereference_op => {
                let name = parse_identifier(only_child(part, "dereference operator")?)?.to_string();
                match expr {
                    Expr::UnresolvedAttribute(mut parts) => {
                        parts.push(name);
                        expr = Expr::UnresolvedAttribute(parts);
                    }
                    _ => {
                        expr = Expr::UnresolvedExtractValue(UnresolvedExtractValue::new(
                            Box::new(expr),
                            Box::new(Expr::string_lit(name)),
                        ))
                    }
                }
            }
            Rule::subscript_op => {
                let extraction = parse_expression(only_child(part, "subscript operator")?)?;
                expr = Expr::UnresolvedExtractValue(UnresolvedExtractValue::new(Box::new(expr), Box::new(extraction)));
            }
            _ => return Err(Error::message(format!("unsupported primary suffix {:?}", part.as_rule()))),
        }
    }
    Ok(Ast::Expr(expr))
}

fn parse_function_call(pair: Pair<Rule>) -> Result<Expr> {
    let mut pairs = pair.into_inner();
    let name = parse_identifier(next_pair(&mut pairs, "function name")?)?.to_string();
    let args_pair = next_pair(&mut pairs, "function arguments")?;
    let args = args_pair.into_inner().map(parse_expression).collect::<Result<Vec<_>>>()?;
    Ok(Expr::unresolved_function(name, args))
}

fn parse_cast(pair: Pair<Rule>) -> Result<Expr> {
    let mut pairs = pair.into_inner();
    let child = parse_expression(next_pair(&mut pairs, "cast expression")?)?;
    let data_type = parse_data_type_pair(next_pair(&mut pairs, "cast data type")?)?;
    Ok(child.cast(data_type))
}

fn parse_searched_case(pair: Pair<Rule>) -> Result<Expr> {
    let mut branches = Vec::new();
    let mut else_value = Expr::null_lit();

    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::when_clause => branches.push(parse_when_clause(item)?),
            _ => else_value = parse_expression(item)?,
        }
    }

    Ok(Expr::ScalarFunction(Box::new(CaseWhen::new(branches, else_value))))
}

fn parse_simple_case(pair: Pair<Rule>) -> Result<Expr> {
    let mut pairs = pair.into_inner();
    let expr = parse_expression(next_pair(&mut pairs, "simple case expression")?)?;
    let mut branches = Vec::new();
    let mut else_value = Expr::null_lit();

    for item in pairs {
        match item.as_rule() {
            Rule::when_clause => {
                let (condition, value) = parse_when_clause(item)?;
                branches.push((expr.clone().eq(condition), value));
            }
            _ => else_value = parse_expression(item)?,
        }
    }

    Ok(Expr::ScalarFunction(Box::new(CaseWhen::new(branches, else_value))))
}

fn parse_when_clause(pair: Pair<Rule>) -> Result<(Expr, Expr)> {
    let mut pairs = pair.into_inner();
    let condition = parse_expression(next_pair(&mut pairs, "case when condition")?)?;
    let value = parse_expression(next_pair(&mut pairs, "case then value")?)?;
    Ok((condition, value))
}

fn parse_data_type_pair(mut pair: Pair<Rule>) -> Result<DataType> {
    loop {
        match pair.as_rule() {
            Rule::single_data_type | Rule::data_type => pair = only_child(pair, "data type")?,
            Rule::primitive_data_type => return parse_identifier(only_child(pair, "primitive data type")?)?.parse(),
            Rule::array_data_type => {
                let child = only_child(pair, "array data type")?;
                return Ok(DataType::Array(Box::new(parse_data_type_pair(child)?)));
            }
            Rule::struct_data_type => {
                let fields = pair.into_inner().map(parse_complex_col_type).collect::<Result<Vec<_>>>()?;
                validate_unique_fields(&fields)?;
                return Ok(DataType::Struct(fields));
            }
            Rule::identifier => return parse_identifier(pair)?.parse(),
            _ => {
                let rule = pair.as_rule();
                let mut pairs = pair.into_inner();
                if pairs.len() == 1 {
                    pair = pairs.next().ok_or_else(|| Error::message("expected data type child"))?;
                } else {
                    return Err(Error::message(format!("unsupported data type parser node {rule:?}")));
                }
            }
        }
    }
}

fn parse_table_schema_pair(mut pair: Pair<Rule>) -> Result<Vec<Field>> {
    if matches!(pair.as_rule(), Rule::single_table_schema) {
        pair = only_child(pair, "table schema")?;
    }
    let mut fields = Vec::new();
    let pairs = match pair.as_rule() {
        Rule::col_type_list => pair.into_inner(),
        _ => return Err(Error::message(format!("expected table schema, got {:?}", pair.as_rule()))),
    };
    for item in pairs {
        fields.push(parse_col_type(item)?);
    }
    validate_unique_fields(&fields)?;
    Ok(fields)
}

fn parse_col_type(pair: Pair<Rule>) -> Result<Field> {
    let mut pairs = pair.into_inner();
    let name = parse_identifier(next_pair(&mut pairs, "field name")?)?.to_string();
    let data_type = parse_data_type_pair(next_pair(&mut pairs, "field data type")?)?;
    Ok(Field::new(name, data_type))
}

fn parse_complex_col_type(pair: Pair<Rule>) -> Result<Field> {
    let mut pairs = pair.into_inner();
    let name = parse_identifier(next_pair(&mut pairs, "struct field name")?)?.to_string();
    let data_type = parse_data_type_pair(next_pair(&mut pairs, "struct field data type")?)?;
    Ok(Field::new(name, data_type))
}

fn validate_unique_fields(fields: &[Field]) -> Result<()> {
    for (index, field) in fields.iter().enumerate() {
        if fields[..index].iter().any(|existing| existing.name == field.name) {
            return Err(Error::message(format!("duplicate field '{}'", field.name)));
        }
    }
    Ok(())
}

fn parse_constant(pair: Pair<Rule>) -> Result<Expr> {
    let inner = only_child(pair, "constant")?;
    match inner.as_rule() {
        Rule::NULL => Ok(Expr::null_lit()),
        Rule::number => parse_number(only_child(inner, "number")?),
        Rule::boolean_value => Ok(Expr::boolean_lit(inner.as_str().eq_ignore_ascii_case("true"))),
        Rule::STRING => parse_string_constant(inner).map(Expr::string_lit),
        _ => Err(Error::message(format!("unsupported constant {:?}", inner.as_rule()))),
    }
}

fn parse_number(pair: Pair<Rule>) -> Result<Expr> {
    match pair.as_rule() {
        Rule::integer_literal => {
            let value = pair
                .as_str()
                .parse::<i64>()
                .map_err(|err| Error::message(format!("invalid integer literal '{}': {err}", pair.as_str())))?;
            if i32::try_from(value).is_ok() {
                Ok(Expr::int_lit(value as i32))
            } else {
                Ok(Expr::long_lit(value))
            }
        }
        Rule::big_int_literal => {
            let text = pair.as_str();
            let text = &text[..text.len() - 1];
            text.parse::<i64>()
                .map(Expr::long_lit)
                .map_err(|err| Error::message(format!("invalid bigint literal '{}': {err}", pair.as_str())))
        }
        Rule::decimal_literal => pair
            .as_str()
            .parse::<f64>()
            .map(Expr::double_lit)
            .map_err(|err| Error::message(format!("invalid decimal literal '{}': {err}", pair.as_str()))),
        Rule::float_literal => {
            let text = pair.as_str();
            let text = &text[..text.len() - 1];
            text.parse::<f32>()
                .map(Expr::float_lit)
                .map_err(|err| Error::message(format!("invalid float literal '{}': {err}", pair.as_str())))
        }
        Rule::double_literal => {
            let text = pair.as_str();
            let text = &text[..text.len() - 1];
            text.parse::<f64>()
                .map(Expr::double_lit)
                .map_err(|err| Error::message(format!("invalid double literal '{}': {err}", pair.as_str())))
        }
        _ => Err(Error::message(format!("unsupported number literal {:?}", pair.as_rule()))),
    }
}

fn parse_string_constant(pair: Pair<Rule>) -> Result<String> {
    let raw = pair.as_str();
    let raw = &raw[1..raw.len() - 1];
    let mut result = String::new();
    let mut chars = raw.chars();

    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(escaped) = chars.next() {
                match escaped {
                    '\\' => result.push('\\'),
                    '\'' => result.push('\''),
                    '"' => result.push('"'),
                    'n' => result.push('\n'),
                    't' => result.push('\t'),
                    'r' => result.push('\r'),
                    other => result.push(other),
                }
            }
        } else {
            result.push(ch);
        }
    }

    Ok(result)
}

fn parse_star(pair: Pair<Rule>) -> Result<Expr> {
    let pairs = pair.into_inner().collect::<Vec<_>>();
    if pairs.len() <= 1 {
        Ok(Expr::UnresolvedStar(Vec::new()))
    } else {
        let target = pairs
            .into_iter()
            .take_while(|pair| pair.as_rule() != Rule::ASTERISK)
            .map(parse_identifier)
            .map_ok(ToString::to_string)
            .collect::<Result<Vec<_>>>()?;
        Ok(Expr::UnresolvedStar(target))
    }
}

fn parse_column_reference(pair: Pair<Rule>) -> Result<Expr> {
    Ok(Expr::attr(parse_identifier(pair)?))
}

fn only_child<'i>(pair: Pair<'i, Rule>, context: &str) -> Result<Pair<'i, Rule>> {
    let mut pairs = pair.into_inner();
    next_pair(&mut pairs, context)
}

fn next_pair<'i>(pairs: &mut Pairs<'i, Rule>, context: &str) -> Result<Pair<'i, Rule>> {
    pairs
        .next()
        .ok_or_else(|| Error::message(format!("{context} is missing parser node")))
}

fn parse_identifier(mut pair: Pair<'_, Rule>) -> Result<&str> {
    loop {
        match pair.as_rule() {
            Rule::unquoted_identifier => return Ok(pair.as_str()),
            Rule::quoted_identifier => {
                let text = pair.as_str();
                return Ok(&text[1..text.len() - 1]);
            }
            _ => {
                let mut pairs = pair.into_inner();
                if pairs.len() == 1 {
                    pair = pairs.next().ok_or_else(|| Error::message("expected identifier child"))?;
                } else {
                    return Err(Error::message(format!("identifier expected one child, got {}", pairs.len())));
                }
            }
        }
    }
}

fn parse_binary_operator(pair: Pair<Rule>) -> Result<Operator> {
    match pair.as_rule() {
        Rule::PLUS => Ok(Operator::Plus),
        Rule::MINUS => Ok(Operator::Minus),
        Rule::ASTERISK => Ok(Operator::Multiply),
        Rule::SLASH => Ok(Operator::Divide),
        Rule::PERCENT => Ok(Operator::Modulo),
        Rule::AMPERSAND => Ok(Operator::BitAnd),
        Rule::PIPE => Ok(Operator::BitOr),
        Rule::HAT => Ok(Operator::BitXor),
        Rule::SHIFT_LEFT => Ok(Operator::BitShiftLeft),
        Rule::SHIFT_RIGHT => Ok(Operator::BitShiftRight),
        Rule::SHIFT_RIGHT_UNSIGNED => Ok(Operator::BitShiftRightUnsigned),
        _ => Err(Error::message(format!("unsupported binary operator {:?}", pair.as_rule()))),
    }
}

fn parse_comparison_operator(pair: Pair<Rule>) -> Result<Operator> {
    match pair.as_rule() {
        Rule::EQ => Ok(Operator::Eq),
        Rule::NEQ | Rule::NEQJ | Rule::NSEQ => Ok(Operator::NotEq),
        Rule::LT => Ok(Operator::Lt),
        Rule::LTE => Ok(Operator::LtEq),
        Rule::GT => Ok(Operator::Gt),
        Rule::GTE => Ok(Operator::GtEq),
        _ => Err(Error::message(format!("unsupported comparison operator {:?}", pair.as_rule()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_arithmetic_predicate() {
        let expr = parse_expr("id % 2 = 0").unwrap();
        assert!(matches!(
            expr,
            Expr::BinaryOperator(crate::core::expr::BinaryOperator { op: Operator::Eq, .. })
        ));
    }

    #[test]
    fn parse_unary_arithmetic_functions() {
        let neg = parse_expr("-id").unwrap();
        let Expr::ScalarFunction(function) = neg else {
            panic!("expected scalar function");
        };
        assert_eq!(function.name(), "negative");

        let bit_not = parse_expr("~id").unwrap();
        let Expr::ScalarFunction(function) = bit_not else {
            panic!("expected scalar function");
        };
        assert_eq!(function.name(), "bit_not");
    }

    #[test]
    fn parse_select_where() {
        let plan = parse_query("select id, name as user_name from tbl where id > 1").unwrap();
        let LogicalPlan::Project(project) = plan else {
            panic!("expected project");
        };
        assert_eq!(project.project_list.len(), 2);
        assert!(matches!(project.child.as_ref(), LogicalPlan::Filter(_)));
    }

    #[test]
    fn parse_left_join_relation() {
        let plan =
            parse_query("select a.id, b.name from tbl a left join json_file_lookup b on a.cate_id = b.cate_id where a.id > 0")
                .unwrap();
        let LogicalPlan::Project(project) = plan else {
            panic!("expected project");
        };
        let LogicalPlan::Filter(filter) = project.child.as_ref() else {
            panic!("expected filter");
        };
        let LogicalPlan::Join(join) = filter.child.as_ref() else {
            panic!("expected join");
        };
        assert_eq!(join.join_type, JoinType::LeftOuter);
        assert!(join.condition.is_some());
        assert!(matches!(join.left.as_ref(), LogicalPlan::SubqueryAlias(_)));
        assert!(matches!(join.right.as_ref(), LogicalPlan::SubqueryAlias(_)));
    }

    #[test]
    fn parse_inner_join_relation() {
        let plan = parse_query("select a.id from tbl a join other b on a.id = b.id").unwrap();
        let LogicalPlan::Project(project) = plan else {
            panic!("expected project");
        };
        let LogicalPlan::Join(join) = project.child.as_ref() else {
            panic!("expected join");
        };
        assert_eq!(join.join_type, JoinType::Inner);
    }

    #[test]
    fn parse_single_lateral_view() {
        let plan = parse_query("select id, item from tbl lateral view explode(tags) e as item").unwrap();
        let LogicalPlan::Project(project) = plan else {
            panic!("expected project");
        };
        assert!(matches!(project.child.as_ref(), LogicalPlan::Generate(_)));
    }

    #[test]
    fn reject_multiple_lateral_views() {
        assert!(
            parse_query("select id from tbl lateral view explode(tags) e as item lateral view explode(tags) e2 as item2")
                .is_err()
        );
    }

    #[test]
    fn parse_function_and_cast() {
        let expr = parse_expr("cast(substr(name, 1, 2) as string)").unwrap();
        assert!(matches!(expr, Expr::Cast(_)));
    }

    #[test]
    fn parse_case_when_expressions() {
        let searched = parse_expr("case when id > 1 then 'big' else 'small' end").unwrap();
        assert!(matches!(searched, Expr::ScalarFunction(_)));

        let simple = parse_expr("case id when 1 then 'one' else 'other' end").unwrap();
        assert!(matches!(simple, Expr::ScalarFunction(_)));
    }

    #[test]
    fn parse_subscript_expression() {
        let expr = parse_expr("tags[0]").unwrap();
        assert!(matches!(expr, Expr::UnresolvedExtractValue(_)));
    }

    #[test]
    fn parse_complex_data_type() {
        let data_type = parse_data_type("array<struct<id:int,name:string>>").unwrap();
        assert_eq!(data_type.to_string(), "array<struct<id:int,name:string>>");
    }

    #[test]
    fn parse_table_schema() {
        let fields = super::parse_table_schema("id:int, name string, tags array<string>").unwrap();
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[2].data_type.to_string(), "array<string>");
    }

    #[test]
    fn parse_date_timestamp_binary_data_types() {
        let fields = super::parse_table_schema("d date, ts timestamp, raw binary").unwrap();
        assert_eq!(fields[0].data_type, DataType::Date);
        assert_eq!(fields[1].data_type, DataType::Timestamp);
        assert_eq!(fields[2].data_type, DataType::Binary);
    }

    #[test]
    fn parse_cast_with_complex_data_type() {
        let expr = parse_expr("cast(payload as struct<id:int,name:string>)").unwrap();
        let Expr::Cast(cast) = expr else {
            panic!("expected cast");
        };
        assert_eq!(cast.data_type.to_string(), "struct<id:int,name:string>");
    }

    #[test]
    fn parse_null_literal_type() {
        let expr = parse_expr("null").unwrap();
        let Expr::Literal(literal) = expr else {
            panic!("expected literal");
        };
        assert_eq!(literal.data_type, DataType::Null);
    }
}
