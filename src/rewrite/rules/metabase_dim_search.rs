//! Rewrites Metabase "dimension search" queries by eliminating a redundant join.
//!
//! ## Pattern
//!
//! ```sql
//! SELECT  <dim>.<id>    AS <id_alias>,
//!         <dim>.<name>  AS <name_alias>
//! FROM    <dim_table>   [AS <dim_alias>]
//! [LEFT|INNER] JOIN <anything>  [AS <join_alias>]
//!   ON  <dim>.<id> = <join>.<fk>
//! WHERE   [join-only predicates  -- dropped]
//!   AND   [dim-only predicates   -- kept]
//! [GROUP BY / ORDER BY / LIMIT   -- preserved]
//! ```
//!
//! Conditions for a safe rewrite:
//! 1. Exactly one JOIN.
//! 2. Exactly two SELECT columns: one id, one name, both from the dim table.
//!    The join-side FK (equal to the dim PK via the equi-join) is also accepted
//!    and replaced with the dim PK in the output.
//! 3. No WHERE predicate references both table sides simultaneously.
//!    Join-only predicates are silently dropped (vacuous after join removal).
//!
//! ## Rewritten to
//!
//! ```sql
//! SELECT  <dim_table>.<id>    AS <id_alias>,
//!         <dim_table>.<name>  AS <name_alias>
//! FROM    <dim_table>
//! WHERE   <dim-only predicates>
//! GROUP BY <dim_table>.<id>, <dim_table>.<name>
//! [ORDER BY / LIMIT — preserved]
//! ```

use sqlparser::ast::helpers::attached_token::AttachedToken;
use sqlparser::ast::{
    BinaryOperator, Expr, FunctionArg, FunctionArgExpr, FunctionArguments, GroupByExpr, Ident,
    Join, JoinConstraint, JoinOperator, ObjectName, OrderBy, OrderByExpr, OrderByKind, Query,
    Select, SelectFlavor, SelectItem, SetExpr, Statement, TableAlias, TableFactor, TableWithJoins,
};

use crate::rewrite::{RewriteRule, util};

// ── Rule ──────────────────────────────────────────────────────────────────────

#[derive(Debug, Default)]
pub struct MetabaseDimSearchRule;

impl MetabaseDimSearchRule {
    pub fn new() -> Self {
        Self
    }
}

impl RewriteRule for MetabaseDimSearchRule {
    fn name(&self) -> &'static str {
        "metabase_dim_search"
    }

    fn try_rewrite(&self, stmt: &Statement) -> Option<Statement> {
        let query = match stmt {
            Statement::Query(q) => q.as_ref(),
            _ => return None,
        };
        let select = match query.body.as_ref() {
            SetExpr::Select(s) => s.as_ref(),
            _ => return None,
        };
        let m = extract_match(select)?;
        Some(Statement::Query(Box::new(build_query(&m, query))))
    }
}

// ── Match record ──────────────────────────────────────────────────────────────

struct Match {
    dim_table: ObjectName,
    dim_ref: String,
    join_ref: String,
    pk_col: Ident,
    fk_col: Ident,
    name_col: Ident,
    id_alias: Option<Ident>,
    name_alias: Option<Ident>,
    dim_predicates: Vec<Expr>,
}

// ── Core matching ─────────────────────────────────────────────────────────────

fn extract_match(select: &Select) -> Option<Match> {
    // Exactly one FROM table with exactly one JOIN.
    let [from] = select.from.as_slice() else { return None };
    let [join] = from.joins.as_slice() else { return None };

    let (dim_table, dim_ref) = util::table_name_and_ref(&from.relation)?;
    let join_ref = join_alias(join)?;

    // Equi-join: dim.pk = join.fk  (either column order accepted).
    let (pk_col, fk_col) = equi_join(join, &dim_ref, &join_ref)?;

    // Exactly 2 SELECT columns: id + name, both from the dim table.
    // The join-side FK column equals the dim PK via the equi-join and is
    // also accepted; it is replaced with the dim PK in the output.
    let (id_alias, name_col, name_alias) =
        id_and_name(&select.projection, &dim_ref, &join_ref, &pk_col, &fk_col)?;

    // WHERE: keep dim-only predicates, drop join-only predicates,
    // bail if any predicate touches both sides simultaneously.
    let dim_predicates = split_where(select.selection.as_ref(), &dim_ref, &join_ref)?;

    Some(Match { dim_table, dim_ref, join_ref, pk_col, fk_col, name_col, id_alias, name_alias, dim_predicates })
}

// ── JOIN helpers ──────────────────────────────────────────────────────────────

/// Effective reference name for the join side (alias or last name component).
fn join_alias(join: &Join) -> Option<String> {
    match &join.relation {
        TableFactor::Table { name, alias, .. } => Some(match alias {
            Some(TableAlias { name: a, columns, .. }) if columns.is_empty() => a.value.clone(),
            None => name.0.last()?.as_ident()?.value.clone(),
            _ => return None,
        }),
        TableFactor::Derived { alias: Some(TableAlias { name, columns, .. }), .. }
            if columns.is_empty() =>
        {
            Some(name.value.clone())
        }
        _ => None,
    }
}

/// Extract `(dim_pk, join_fk)` from the equi-join ON clause.
fn equi_join(join: &Join, dim_ref: &str, join_ref: &str) -> Option<(Ident, Ident)> {
    let on = match &join.join_operator {
        JoinOperator::Inner(JoinConstraint::On(e))
        | JoinOperator::Left(JoinConstraint::On(e))
        | JoinOperator::LeftOuter(JoinConstraint::On(e))
        | JoinOperator::RightOuter(JoinConstraint::On(e))
        | JoinOperator::FullOuter(JoinConstraint::On(e)) => e,
        _ => return None,
    };
    let (lhs, rhs) = match on {
        Expr::BinaryOp { left, op: BinaryOperator::Eq, right } => (left.as_ref(), right.as_ref()),
        _ => return None,
    };
    try_equi(lhs, rhs, dim_ref, join_ref).or_else(|| try_equi(rhs, lhs, dim_ref, join_ref))
}

fn try_equi(left: &Expr, right: &Expr, dim_ref: &str, join_ref: &str) -> Option<(Ident, Ident)> {
    let (lt, pk) = util::qualified_col(left)?;
    let (jt, fk) = util::qualified_col(right)?;
    (util::ident_matches(&lt, dim_ref) && util::ident_matches(&jt, join_ref)).then_some((pk, fk))
}

// ── SELECT helpers ────────────────────────────────────────────────────────────

/// Accepts exactly 2 columns: one id column and one non-id dim column.
///
/// The id column may be `dim_ref.pk_col` (dim PK) or `join_ref.fk_col`
/// (join-side FK, which equals the dim PK via the equi-join).
///
/// Returns `(id_alias, name_col, name_alias)`.
fn id_and_name(
    projection: &[SelectItem],
    dim_ref: &str,
    join_ref: &str,
    pk_col: &Ident,
    fk_col: &Ident,
) -> Option<(Option<Ident>, Ident, Option<Ident>)> {
    let [a, b] = projection else { return None };

    let (ea, aa) = item_col(a)?;
    let (eb, ab) = item_col(b)?;
    let (ta, ca) = util::qualified_col(ea)?;
    let (tb, cb) = util::qualified_col(eb)?;

    let is_id = |t: &Ident, c: &Ident| -> bool {
        (util::ident_matches(t, dim_ref) && c.value == pk_col.value)
            || (util::ident_matches(t, join_ref) && c.value == fk_col.value)
    };
    let is_dim_name = |t: &Ident, c: &Ident| -> bool {
        util::ident_matches(t, dim_ref) && c.value != pk_col.value
    };

    if is_id(&ta, &ca) && is_dim_name(&tb, &cb) {
        Some((aa, cb, ab))
    } else if is_id(&tb, &cb) && is_dim_name(&ta, &ca) {
        Some((ab, ca, aa))
    } else {
        None
    }
}

fn item_col(item: &SelectItem) -> Option<(&Expr, Option<Ident>)> {
    match item {
        SelectItem::ExprWithAlias { expr, alias } => Some((expr, Some(alias.clone()))),
        SelectItem::UnnamedExpr(expr) => Some((expr, None)),
        _ => None,
    }
}

// ── WHERE helpers ─────────────────────────────────────────────────────────────

/// Splits AND-joined predicates by table side:
/// - dim-only  → kept (alias refs rewritten to canonical table name in output)
/// - join-only → dropped (become vacuous after join removal)
/// - both      → bail (`None`): semantics would change
fn split_where(selection: Option<&Expr>, dim_ref: &str, join_ref: &str) -> Option<Vec<Expr>> {
    let Some(expr) = selection else { return Some(vec![]) };

    let mut predicates = Vec::new();
    util::collect_and_predicates(expr, &mut predicates);

    let mut kept = Vec::new();
    for pred in predicates {
        match (refs_table(pred, dim_ref), refs_table(pred, join_ref)) {
            (true, true) => return None,   // cross-side predicate — bail
            (false, true) => {}            // join-only — drop (vacuous)
            _ => kept.push(pred.clone()),  // dim-only or unqualified — keep
        }
    }
    Some(kept)
}

fn refs_table(expr: &Expr, tref: &str) -> bool {
    match expr {
        Expr::CompoundIdentifier(parts) if parts.len() >= 2 => {
            parts[parts.len() - 2].value.eq_ignore_ascii_case(tref)
        }
        Expr::BinaryOp { left, right, .. } => {
            refs_table(left, tref) || refs_table(right, tref)
        }
        Expr::UnaryOp { expr: e, .. }
        | Expr::IsNull(e)
        | Expr::IsNotNull(e)
        | Expr::Nested(e) => refs_table(e, tref),
        Expr::Function(f) => {
            if let FunctionArguments::List(list) = &f.args {
                list.args.iter().any(|a| {
                    matches!(a, FunctionArg::Unnamed(FunctionArgExpr::Expr(e)) if refs_table(e, tref))
                })
            } else {
                false
            }
        }
        Expr::Like { expr: e, .. } | Expr::ILike { expr: e, .. } => refs_table(e, tref),
        _ => false,
    }
}

// ── Query builder ─────────────────────────────────────────────────────────────

/// Rewrite a single ORDER BY expression:
/// - `join_ref.fk_col`  → `dim_table.pk_col`  (equal by equi-join)
/// - `dim_ref.col`      → `dim_table.col`      (expand alias)
fn rewrite_order_expr(expr: &Expr, m: &Match) -> Expr {
    if let Some((tbl, col)) = util::qualified_col(expr)
        && util::ident_matches(&tbl, &m.join_ref)
        && col.value == m.fk_col.value
    {
        return util::qualified_col_expr(&m.dim_table, &m.pk_col);
    }
    util::rewrite_col_refs(expr, &m.dim_ref, &m.dim_table)
}

fn rewrite_order_by(order_by: Option<&OrderBy>, m: &Match) -> Option<OrderBy> {
    let ob = order_by?;
    let kind = match &ob.kind {
        OrderByKind::Expressions(exprs) => OrderByKind::Expressions(
            exprs
                .iter()
                .map(|e| OrderByExpr {
                    expr: rewrite_order_expr(&e.expr, m),
                    options: e.options,
                    with_fill: e.with_fill.clone(),
                })
                .collect(),
        ),
        other => other.clone(),
    };
    Some(OrderBy { kind, interpolate: ob.interpolate.clone() })
}

fn build_query(m: &Match, original: &Query) -> Query {
    let id_expr = util::qualified_col_expr(&m.dim_table, &m.pk_col);
    let name_expr = util::qualified_col_expr(&m.dim_table, &m.name_col);

    let proj = |expr: Expr, alias: &Option<Ident>| match alias {
        Some(a) => SelectItem::ExprWithAlias { expr, alias: a.clone() },
        None => SelectItem::UnnamedExpr(expr),
    };

    let from = TableWithJoins {
        relation: TableFactor::Table {
            name: m.dim_table.clone(),
            alias: None,
            args: None,
            with_hints: vec![],
            version: None,
            partitions: vec![],
            with_ordinality: false,
            index_hints: vec![],
            json_path: None,
            sample: None,
        },
        joins: vec![],
    };

    let selection = m
        .dim_predicates
        .iter()
        .map(|p| util::rewrite_col_refs(p, &m.dim_ref, &m.dim_table))
        .reduce(|acc, p| Expr::BinaryOp {
            left: Box::new(acc),
            op: BinaryOperator::And,
            right: Box::new(p),
        });

    let select = Select {
        select_token: AttachedToken::empty(),
        optimizer_hint: None,
        select_modifiers: None,
        distinct: None,
        top: None,
        top_before_distinct: false,
        projection: vec![proj(id_expr.clone(), &m.id_alias), proj(name_expr.clone(), &m.name_alias)],
        exclude: None,
        into: None,
        from: vec![from],
        lateral_views: vec![],
        prewhere: None,
        selection,
        connect_by: vec![],
        group_by: GroupByExpr::Expressions(vec![id_expr, name_expr], vec![]),
        cluster_by: vec![],
        distribute_by: vec![],
        sort_by: vec![],
        having: None,
        named_window: vec![],
        qualify: None,
        window_before_qualify: false,
        value_table_mode: None,
        flavor: SelectFlavor::Standard,
    };

    Query {
        body: Box::new(SetExpr::Select(Box::new(select))),
        with: None,
        order_by: rewrite_order_by(original.order_by.as_ref(), m),
        limit_clause: original.limit_clause.clone(),
        fetch: original.fetch.clone(),
        locks: original.locks.clone(),
        for_clause: original.for_clause.clone(),
        settings: original.settings.clone(),
        format_clause: original.format_clause.clone(),
        pipe_operators: vec![],
    }
}
