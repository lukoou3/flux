use std::collections::HashMap;
use std::fmt::Debug;

use crate::core::analysis::lookup_function;
use crate::core::expr::{Alias, AttributeReference, Expr, GetArrayItem, GetStructField, Literal};
use crate::core::logical_plan::{Aggregate, Expression, LogicalPlan, LookupRelation, Project, RelationPlaceholder};
use crate::core::session::Session;
use crate::core::tree_node::{Transformed, TreeNode, TreeNodeRecursion};
use crate::core::{DataType, Value};
use crate::error::{Error, Result};

pub trait AnalyzerRule: Debug {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>>;

    fn name(&self) -> &str;
}

#[derive(Debug)]
pub struct ResolveRelations {
    session: Session,
}

impl ResolveRelations {
    pub fn new(session: Session) -> Self {
        Self { session }
    }
}

impl AnalyzerRule for ResolveRelations {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up(|plan| match &plan {
            LogicalPlan::UnresolvedRelation(ident) => match self.session.resolve_relation(ident) {
                Some(relation) => Ok(Transformed::yes(qualify_relation(relation, ident))),
                None => Ok(Transformed::no(plan)),
            },
            _ => Ok(Transformed::no(plan)),
        })
    }

    fn name(&self) -> &str {
        "ResolveRelations"
    }
}

fn qualify_relation(relation: LogicalPlan, qualifier: &str) -> LogicalPlan {
    let qualifier = vec![qualifier.to_string()];
    match relation {
        LogicalPlan::RelationPlaceholder(relation) => LogicalPlan::RelationPlaceholder(RelationPlaceholder::new(
            relation.name,
            relation
                .output
                .into_iter()
                .map(|attribute| attribute.with_qualifier(qualifier.clone()))
                .collect(),
        )),
        LogicalPlan::LookupRelation(relation) => LogicalPlan::LookupRelation(LookupRelation::new(
            relation.name,
            relation
                .output
                .into_iter()
                .map(|attribute| attribute.with_qualifier(qualifier.clone()))
                .collect(),
        )),
        relation => relation,
    }
}

#[derive(Debug)]
pub struct ResolveReferences;

impl AnalyzerRule for ResolveReferences {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up(|plan| match plan {
            plan if !plan.children_resolved() => Ok(Transformed::no(plan)),
            LogicalPlan::Project(Project { project_list, child }) if contains_star_list(&project_list)? => {
                let mut expanded = Vec::new();
                for expr in project_list {
                    match expr {
                        Expr::UnresolvedStar(target) => expanded.extend(expand(child.as_ref(), &target)?),
                        Expr::UnresolvedAlias(child_expr) => match *child_expr {
                            Expr::UnresolvedStar(target) => expanded.extend(expand(child.as_ref(), &target)?),
                            expr => expanded.push(Expr::UnresolvedAlias(Box::new(expr))),
                        },
                        expr => expanded.push(expr),
                    }
                }
                Ok(Transformed::yes(LogicalPlan::Project(Project {
                    project_list: expanded,
                    child,
                })))
            }
            plan if contains_star_plan(&plan)? => Err(Error::message(format!("'*' can only be used in project list: {plan:?}"))),
            plan => {
                let (dict, qualified) = attribute_maps(plan.child_attributes()?);
                plan.map_expressions(|expr| resolve_expr(expr, &dict, &qualified))
            }
        })
    }

    fn name(&self) -> &str {
        "ResolveReferences"
    }
}

#[derive(Debug)]
pub struct ResolveAliases;

impl AnalyzerRule for ResolveAliases {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up(|plan| match plan {
            LogicalPlan::Project(Project { project_list, child }) if child.resolved() && has_unresolved_alias(&project_list) => {
                Ok(Transformed::yes(LogicalPlan::Project(Project {
                    project_list: assign_aliases(project_list)?,
                    child,
                })))
            }
            LogicalPlan::Aggregate(Aggregate {
                grouping_exprs,
                aggregate_exprs,
                child,
            }) if child.resolved() && has_unresolved_alias(&aggregate_exprs) => {
                Ok(Transformed::yes(LogicalPlan::Aggregate(Aggregate {
                    grouping_exprs,
                    aggregate_exprs: assign_aliases(aggregate_exprs)?,
                    child,
                })))
            }
            LogicalPlan::Expression(Expression { expr, child })
                if child.resolved() && matches!(expr, Expr::UnresolvedAlias(_)) =>
            {
                let mut exprs = assign_aliases(vec![expr])?;
                let Some(expr) = exprs.pop() else {
                    return Err(Error::message("expression alias assignment produced no expression"));
                };
                Ok(Transformed::yes(LogicalPlan::Expression(Expression { expr, child })))
            }
            plan => Ok(Transformed::no(plan)),
        })
    }

    fn name(&self) -> &str {
        "ResolveAliases"
    }
}

#[derive(Debug)]
pub struct ResolveFunctions;

impl AnalyzerRule for ResolveFunctions {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up(|plan| match plan {
            plan if !plan.children_resolved() => Ok(Transformed::no(plan)),
            plan => plan.map_expressions(|expr| {
                expr.transform_up(|expr| match expr {
                    Expr::UnresolvedFunction(function) if function.arguments.iter().all(Expr::resolved) => {
                        lookup_function(&function.name, function.arguments).map(Transformed::yes)
                    }
                    Expr::UnresolvedGenerator(generator) if generator.arguments.iter().all(Expr::resolved) => {
                        let name = generator.name;
                        let expr = lookup_function(&name, generator.arguments)?;
                        match expr {
                            Expr::Generator(_) => Ok(Transformed::yes(expr)),
                            expr => Err(Error::message(format!(
                                "{name} is expected to be a generator, but resolved to {}",
                                expr.sql()
                            ))),
                        }
                    }
                    expr => Ok(Transformed::no(expr)),
                })
            }),
        })
    }

    fn name(&self) -> &str {
        "ResolveFunctions"
    }
}

#[derive(Debug)]
pub struct ResolveGenerate;

impl AnalyzerRule for ResolveGenerate {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up(|plan| match plan {
            LogicalPlan::Generate(generate) if !generate.child.resolved() || !generate.generator.resolved() => {
                Ok(Transformed::no(LogicalPlan::Generate(generate)))
            }
            LogicalPlan::Generate(mut generate) if !generate.resolved() => {
                let Expr::Generator(generator) = &generate.generator else {
                    return Ok(Transformed::no(LogicalPlan::Generate(generate)));
                };

                let element_attrs = generator.element_schema().to_attributes();
                let aliases = generate
                    .generator_output
                    .iter()
                    .map(|expr| match expr {
                        Expr::UnresolvedAttribute(parts) => Ok(parts.join(".")),
                        expr => Err(Error::message(format!("generator output should be unresolved attribute, got {expr:?}"))),
                    })
                    .collect::<Result<Vec<_>>>()?;

                let generator_output = if aliases.len() == element_attrs.len() {
                    aliases
                        .into_iter()
                        .zip(element_attrs)
                        .map(|(name, attribute)| Expr::AttributeReference(attribute.with_name(name)))
                        .collect()
                } else if aliases.is_empty() {
                    element_attrs.into_iter().map(Expr::AttributeReference).collect()
                } else {
                    return Err(Error::message(format!(
                        "the number of aliases supplied in AS does not match generator output columns: expected {}, got {}",
                        element_attrs.len(),
                        aliases.len()
                    )));
                };

                generate.generator_output = generator_output;
                Ok(Transformed::yes(LogicalPlan::Generate(generate)))
            }
            plan => Ok(Transformed::no(plan)),
        })
    }

    fn name(&self) -> &str {
        "ResolveGenerate"
    }
}

type AttributeMap = HashMap<String, Vec<AttributeReference>>;
type QualifiedAttributeMap = HashMap<(String, String), Vec<AttributeReference>>;

fn attribute_maps(attributes: Vec<AttributeReference>) -> (AttributeMap, QualifiedAttributeMap) {
    let mut dict = HashMap::new();
    let mut qualified = HashMap::new();
    for attribute in attributes {
        if let Some(qualifier) = attribute.qualifier.last() {
            qualified
                .entry((qualifier.to_ascii_lowercase(), attribute.name.to_ascii_lowercase()))
                .or_insert_with(Vec::new)
                .push(attribute.clone());
        }
        dict.entry(attribute.name.to_ascii_lowercase())
            .or_insert_with(Vec::new)
            .push(attribute);
    }
    (dict, qualified)
}

fn resolve_expr(expr: Expr, dict: &AttributeMap, qualified: &QualifiedAttributeMap) -> Result<Transformed<Expr>> {
    expr.transform_up(|expr| match expr {
        Expr::UnresolvedAttribute(name_parts) => {
            let (candidates, nested_fields) = match_qualifier_parts(&name_parts, dict, qualified);
            match candidates.as_slice() {
                [] => Ok(Transformed::no(Expr::UnresolvedAttribute(name_parts))),
                [attribute] => {
                    let mut expr = Expr::AttributeReference(attribute.clone());
                    let alias = nested_fields.last().cloned();
                    for nested_field in nested_fields {
                        expr = extract_value(expr, Expr::string_lit(nested_field))?;
                    }
                    if let Some(alias) = alias {
                        expr = expr.alias(alias);
                    }
                    Ok(Transformed::yes(expr))
                }
                _ => {
                    let names = candidates
                        .iter()
                        .map(|attribute| {
                            if attribute.qualifier.is_empty() {
                                attribute.name.clone()
                            } else {
                                format!("{}.{}", attribute.qualifier.join("."), attribute.name)
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    Err(Error::message(format!(
                        "reference '{}' is ambiguous, could be: {names}",
                        name_parts.join(".")
                    )))
                }
            }
        }
        Expr::UnresolvedExtractValue(extract) if extract.child.resolved() => {
            extract_value(*extract.child, *extract.extraction).map(Transformed::yes)
        }
        expr if expr.resolved() => Ok(Transformed::no(expr)),
        expr => Ok(Transformed::no(expr)),
    })
}

fn extract_value(child: Expr, extraction: Expr) -> Result<Expr> {
    match child.data_type() {
        Some(DataType::Array(_)) => Ok(Expr::ScalarFunction(Box::new(GetArrayItem::new(child, extraction)?))),
        Some(DataType::Struct(fields)) => match &extraction {
            Expr::Literal(Literal {
                value: Value::String(value),
                data_type: DataType::String,
            }) => {
                let field_name = value.as_str();
                let Some(ordinal) = fields.iter().position(|field| field.name == field_name) else {
                    return Err(Error::message(format!(
                        "cannot find field '{field_name}' in {}",
                        child.data_type().unwrap()
                    )));
                };
                Ok(Expr::ScalarFunction(Box::new(GetStructField::new(child, ordinal)?)))
            }
            _ => Err(Error::message(format!(
                "struct field name should be string literal, but got {}",
                extraction.sql()
            ))),
        },
        Some(data_type) => Err(Error::message(format!(
            "cannot extract value from expression '{}' of type {data_type}",
            child.sql()
        ))),
        None => Ok(Expr::UnresolvedExtractValue(crate::core::expr::UnresolvedExtractValue::new(
            Box::new(child),
            Box::new(extraction),
        ))),
    }
}

fn match_qualifier_parts(
    name_parts: &[String],
    dict: &AttributeMap,
    qualified: &QualifiedAttributeMap,
) -> (Vec<AttributeReference>, Vec<String>) {
    if name_parts.len() >= 2 {
        let qualifier = name_parts[0].to_ascii_lowercase();
        let name = name_parts[1].to_ascii_lowercase();
        if let Some(attributes) = qualified.get(&(qualifier, name)) {
            return (
                attributes
                    .iter()
                    .map(|attribute| attribute.with_name(name_parts[1].clone()))
                    .collect(),
                name_parts[2..].to_vec(),
            );
        }
    }

    let Some(name) = name_parts.first() else {
        return (Vec::new(), Vec::new());
    };
    let nested_fields = name_parts[1..].to_vec();
    match dict.get(&name.to_ascii_lowercase()) {
        Some(attributes) => (
            attributes.iter().map(|attribute| attribute.with_name(name.clone())).collect(),
            nested_fields,
        ),
        None => (Vec::new(), Vec::new()),
    }
}

fn contains_star_list(exprs: &[Expr]) -> Result<bool> {
    for expr in exprs {
        if contains_star_expr(expr)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn contains_star_plan(plan: &LogicalPlan) -> Result<bool> {
    for expr in plan.expressions() {
        if contains_star_expr(expr)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn contains_star_expr(expr: &Expr) -> Result<bool> {
    let mut contains = false;
    expr.apply(|expr| {
        if matches!(expr, Expr::UnresolvedStar(_)) {
            contains = true;
            Ok(TreeNodeRecursion::Stop)
        } else {
            Ok(TreeNodeRecursion::Continue)
        }
    })?;
    Ok(contains)
}

fn expand(input: &LogicalPlan, target: &[String]) -> Result<Vec<Expr>> {
    let output = input.output()?;
    if target.is_empty() {
        return Ok(output.into_iter().map(Expr::AttributeReference).collect());
    }

    let expanded = output
        .into_iter()
        .filter(|attribute| {
            attribute.qualifier.len() == target.len()
                && attribute
                    .qualifier
                    .iter()
                    .zip(target)
                    .all(|(left, right)| left.eq_ignore_ascii_case(right))
        })
        .map(Expr::AttributeReference)
        .collect::<Vec<_>>();

    if expanded.is_empty() {
        Err(Error::message(format!("cannot resolve '{}.*'", target.join("."))))
    } else {
        Ok(expanded)
    }
}

fn has_unresolved_alias(exprs: &[Expr]) -> bool {
    exprs.iter().any(|expr| matches!(expr, Expr::UnresolvedAlias(_)))
}

fn assign_aliases(exprs: Vec<Expr>) -> Result<Vec<Expr>> {
    exprs
        .into_iter()
        .map(|expr| {
            expr.transform_up(|expr| {
                let expr = match expr {
                    Expr::UnresolvedAlias(child) => match *child {
                        expr @ (Expr::Alias(_) | Expr::AttributeReference(_) | Expr::UnresolvedAttribute(_)) => expr,
                        expr if !expr.resolved() => Expr::UnresolvedAlias(Box::new(expr)),
                        expr => {
                            let name = default_alias_name(&expr).unwrap_or_else(|| expr.sql());
                            Expr::Alias(Alias::new(expr, name))
                        }
                    },
                    expr => expr,
                };
                Ok(Transformed::no(expr))
            })
            .map(|transformed| transformed.data)
        })
        .collect()
}

fn default_alias_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::ScalarFunction(function) => function
            .as_any()
            .downcast_ref::<GetStructField>()
            .map(|function| function.field_name().to_string()),
        Expr::Cast(crate::core::expr::Cast { child, .. }) => match child.as_ref() {
            Expr::Alias(Alias { name, .. }) | Expr::AttributeReference(AttributeReference { name, .. }) => Some(name.clone()),
            child => default_alias_name(child),
        },
        _ => None,
    }
}
