pub mod fk_map;
pub mod rules;
pub mod util;

pub use fk_map::ForeignKeyMap;

use sqlparser::{ast::Statement, dialect::ClickHouseDialect, parser::Parser};

// ── Rule trait ────────────────────────────────────────────────────────────────

/// A single SQL rewrite rule.
///
/// Receives the fully parsed `Statement` and returns either a rewritten
/// `Statement` or `None` to signal no match. Rules are responsible for
/// matching whatever statement shape they care about — SELECT, INSERT, CTE,
/// etc. — and leaving everything else to return `None`.
///
/// Rules must be conservative: return `None` on anything unexpected rather
/// than attempting a partial rewrite.
pub trait RewriteRule: Send + Sync {
    fn name(&self) -> &'static str;
    fn try_rewrite(&self, stmt: &Statement) -> Option<Statement>;
}

// ── Pipeline ──────────────────────────────────────────────────────────────────

/// Try each rule in order. Returns `(sql, Some(rule_name))` on a match, or
/// `(original_sql, None)` when no rule matched.
pub fn maybe_rewrite(sql: &str, rules: &[Box<dyn RewriteRule>]) -> (String, Option<&'static str>) {
    match try_rewrite(sql, rules) {
        Some((rewritten, rule_name)) => (rewritten, Some(rule_name)),
        None => (sql.to_owned(), None),
    }
}

fn try_rewrite(sql: &str, rules: &[Box<dyn RewriteRule>]) -> Option<(String, &'static str)> {
    let stmts = Parser::parse_sql(&ClickHouseDialect {}, sql).ok()?;
    let stmt = match stmts.as_slice() {
        [s] => s,
        _ => return None,
    };
    for rule in rules {
        if let Some(rewritten) = rule.try_rewrite(stmt) {
            return Some((rewritten.to_string(), rule.name()));
        }
    }
    None
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::{RewriteRule, maybe_rewrite, rules::MetabaseDimSearchRule};

    fn rules() -> Vec<Box<dyn RewriteRule>> {
        vec![Box::new(MetabaseDimSearchRule::default())]
    }

    fn assert_rewritten(sql: &str) -> String {
        let (result, rule) = maybe_rewrite(sql, &rules());
        assert!(rule.is_some(), "expected a rule to match, but none did");
        assert!(!result.to_uppercase().contains("JOIN"), "result still has a JOIN:\n{result}");
        result
    }

    fn assert_not_rewritten(sql: &str) {
        let (result, rule) = maybe_rewrite(sql, &rules());
        assert!(rule.is_none(), "expected no rule to match, but '{:?}' fired", rule);
        assert_eq!(result, sql);
    }

    // ── Positive: original Metabase shape ─────────────────────────────────────

    #[test]
    fn baseline_metabase_left_join_subquery() {
        // The query that started everything: Metabase's dim-search pattern with
        // LEFT JOIN to a subquery and FK nullability guards in WHERE.
        let sql = r#"
            SELECT `table_9`.`content_company_id` AS `table_9__content_company_id`,
                   `kwords`.`companies`.`name` AS `p`
            FROM `kwords`.`companies`
            LEFT JOIN (
                SELECT `kwords`.`events_v1`.`content_company_id` AS `content_company_id`
                FROM `kwords`.`events_v1`
            ) AS `table_9`
            ON `kwords`.`companies`.`id` = `table_9`.`content_company_id`
            WHERE (`table_9`.`content_company_id` IS NOT NULL)
              AND (`notEmpty`(`table_9`.`content_company_id`) = 1)
              AND (`positionCaseInsensitiveUTF8`(`kwords`.`companies`.`name`, 'rew') > 0)
            GROUP BY `table_9`.`content_company_id`, `kwords`.`companies`.`name`
            ORDER BY `kwords`.`companies`.`name` ASC
            LIMIT 1000
        "#;
        let r = assert_rewritten(sql);
        assert!(r.contains("positionCaseInsensitiveUTF8"));
        assert!(r.contains("companies"));
        assert!(!r.contains("events_v1"));
        // ORDER BY must not reference the join alias as a table qualifier
        assert!(!r.contains("table_9`.`"), "ORDER BY still references join alias: {r}");
    }

    #[test]
    fn order_by_join_fk_is_rewritten_to_dim_pk() {
        // ORDER BY on the join-side FK must become the dim PK.
        let sql = r#"
            SELECT `table_9`.`content_company_id` AS `table_9__content_company_id`,
                   `kwords`.`companies`.`name` AS `p`
            FROM `kwords`.`companies`
            LEFT JOIN (
                SELECT `kwords`.`events_v1`.`content_company_id` AS `content_company_id`
                FROM `kwords`.`events_v1`
            ) AS `table_9`
            ON `kwords`.`companies`.`id` = `table_9`.`content_company_id`
            WHERE (`table_9`.`content_company_id` IS NOT NULL)
              AND (`positionCaseInsensitiveUTF8`(`kwords`.`companies`.`name`, 'rew') > 0)
            ORDER BY `kwords`.`companies`.`name` ASC, `table_9`.`content_company_id` ASC
            LIMIT 1000
        "#;
        let r = assert_rewritten(sql);
        assert!(!r.contains("table_9`.`"), "join alias still in ORDER BY: {r}");
        assert!(r.contains("companies`.`id"), "dim PK missing from ORDER BY: {r}");
    }

    // ── Positive: broader pattern ─────────────────────────────────────────────

    #[test]
    fn inner_join_is_now_accepted() {
        // INNER JOIN has exactly the same semantics for our purpose.
        let sql = r#"
            SELECT d.id AS id, d.name AS name
            FROM dim d
            INNER JOIN fact f ON d.id = f.dim_id
            WHERE d.name LIKE '%foo%'
            LIMIT 50
        "#;
        assert_rewritten(sql);
    }

    #[test]
    fn plain_table_join_no_subquery() {
        // Join to a bare table rather than a subquery — equally passthrough.
        let sql = r#"
            SELECT d.id AS id, d.name AS label
            FROM companies d
            LEFT JOIN events f ON d.id = f.company_id
            WHERE d.name ILIKE '%acme%'
            LIMIT 100
        "#;
        assert_rewritten(sql);
    }

    #[test]
    fn no_where_clause_at_all() {
        // No WHERE: all dim rows, no join-side guards needed.
        let sql = r#"
            SELECT d.id AS id, d.name AS name
            FROM dim d
            LEFT JOIN fact f ON d.id = f.dim_id
            LIMIT 100
        "#;
        assert_rewritten(sql);
    }

    #[test]
    fn fk_guards_without_search_predicate() {
        // Guards only, no text search — still valid (returns all dim rows
        // that appear in fact).
        let sql = r#"
            SELECT d.id AS id, d.name AS name
            FROM dim d
            LEFT JOIN (SELECT dim_id FROM fact) AS f ON d.id = f.dim_id
            WHERE f.dim_id IS NOT NULL
            LIMIT 100
        "#;
        assert_rewritten(sql);
    }

    #[test]
    fn multiple_dim_only_predicates_are_kept() {
        // Two WHERE predicates both on the dim side — both should survive.
        let sql = r#"
            SELECT d.id AS id, d.name AS name
            FROM dim d
            LEFT JOIN fact f ON d.id = f.dim_id
            WHERE d.name LIKE '%foo%' AND d.active = 1
            LIMIT 50
        "#;
        let r = assert_rewritten(sql);
        assert!(r.contains("active"));
        assert!(r.contains("foo"));
    }

    #[test]
    fn fk_guards_mixed_with_dim_predicate() {
        // Guards dropped, dim predicates kept.
        let sql = r#"
            SELECT d.id AS id, d.name AS name
            FROM dim d
            LEFT JOIN (SELECT dim_id FROM fact) AS f ON d.id = f.dim_id
            WHERE f.dim_id IS NOT NULL
              AND notEmpty(f.dim_id) = 1
              AND d.name LIKE '%bar%'
            LIMIT 50
        "#;
        let r = assert_rewritten(sql);
        assert!(r.contains("bar"));
        assert!(!r.contains("notEmpty"));
        assert!(!r.contains("IS NOT NULL"));
    }

    #[test]
    fn projections_in_reverse_order() {
        // name column first, id column second — order-independent.
        let sql = r#"
            SELECT d.name AS label, d.id AS value
            FROM dim d
            LEFT JOIN fact f ON d.id = f.dim_id
            WHERE d.name LIKE '%bar%'
            LIMIT 100
        "#;
        assert_rewritten(sql);
    }

    #[test]
    fn aliased_dim_table() {
        let sql = r#"
            SELECT c.id AS id, c.name AS name
            FROM companies AS c
            LEFT JOIN events AS e ON c.id = e.company_id
            WHERE c.name LIKE '%foo%'
            LIMIT 100
        "#;
        let r = assert_rewritten(sql);
        assert!(r.contains("companies"));
        assert!(!r.contains("events"));
    }

    // ── Negative: must NOT rewrite ────────────────────────────────────────────

    #[test]
    fn does_not_rewrite_plain_select_no_join() {
        assert_not_rewritten("SELECT id, name FROM companies WHERE name = 'foo'");
    }

    #[test]
    fn join_fk_column_in_select_is_rewritten_to_dim_pk() {
        // The join-side FK column (f.dim_id) equals the dim PK (d.id) by the
        // equi-join ON condition, so it is safe to replace with dim.id and
        // eliminate the join entirely.
        let sql = r#"
            SELECT f.dim_id AS id, d.name AS name
            FROM dim d
            LEFT JOIN fact f ON d.id = f.dim_id
            WHERE d.name LIKE '%foo%'
            LIMIT 50
        "#;
        let r = assert_rewritten(sql);
        assert!(r.contains("id"));
        assert!(r.contains("name"));
    }

    #[test]
    fn does_not_rewrite_three_select_columns() {
        // More than two columns — not the id+name pattern.
        let sql = r#"
            SELECT d.id AS id, d.name AS name, d.code AS code
            FROM dim d
            LEFT JOIN fact f ON d.id = f.dim_id
            WHERE d.name LIKE '%foo%'
            LIMIT 50
        "#;
        assert_not_rewritten(sql);
    }

    #[test]
    fn subquery_with_where_is_rewritten() {
        // The join side has its own WHERE, but since all SELECT columns come
        // from the dim table, the join side contributes nothing to the output.
        // Dropping the join is safe.
        let sql = r#"
            SELECT d.id AS id, d.name AS name
            FROM dim d
            LEFT JOIN (SELECT dim_id FROM fact WHERE active = 1) AS f ON d.id = f.dim_id
            WHERE d.name LIKE '%foo%'
            LIMIT 50
        "#;
        assert_rewritten(sql);
    }

    #[test]
    fn does_not_rewrite_non_equijoin() {
        // Range condition on the join — not a simple equi-join.
        let sql = r#"
            SELECT d.id AS id, d.name AS name
            FROM dim d
            LEFT JOIN fact f ON d.id < f.dim_id
            WHERE d.name LIKE '%foo%'
            LIMIT 50
        "#;
        assert_not_rewritten(sql);
    }

    #[test]
    fn join_only_predicate_is_dropped() {
        // A WHERE predicate that only references the join side is dropped —
        // it is vacuous once the join is removed.
        let sql = r#"
            SELECT d.id AS id, d.name AS name
            FROM dim d
            LEFT JOIN fact f ON d.id = f.dim_id
            WHERE f.status = 'active'
              AND d.name LIKE '%foo%'
            LIMIT 50
        "#;
        let r = assert_rewritten(sql);
        assert!(r.contains("foo"));
        assert!(!r.contains("active"));
    }

    #[test]
    fn does_not_rewrite_cross_side_predicate() {
        // A WHERE predicate that references BOTH the dim and join sides
        // simultaneously cannot be expressed without the join — bail out.
        let sql = r#"
            SELECT d.id AS id, d.name AS name
            FROM dim d
            LEFT JOIN fact f ON d.id = f.dim_id
            WHERE d.name = f.label
            LIMIT 50
        "#;
        assert_not_rewritten(sql);
    }

    #[test]
    fn does_not_rewrite_two_joins() {
        let sql = r#"
            SELECT d.id AS id, d.name AS name
            FROM dim d
            LEFT JOIN fact f ON d.id = f.dim_id
            LEFT JOIN other o ON d.id = o.dim_id
            WHERE d.name LIKE '%foo%'
            LIMIT 50
        "#;
        assert_not_rewritten(sql);
    }

    // ── Multiple rules ────────────────────────────────────────────────────────

    #[test]
    fn first_matching_rule_wins() {
        let rules: Vec<Box<dyn RewriteRule>> =
            vec![Box::new(MetabaseDimSearchRule::default()), Box::new(MetabaseDimSearchRule::default())];
        let sql = r#"
            SELECT d.id AS id, d.name AS name FROM dim d
            LEFT JOIN fact f ON d.id = f.dim_id
            WHERE d.name LIKE '%x%'
            LIMIT 50
        "#;
        let (result, _rule) = maybe_rewrite(sql, &rules);
        assert!(!result.to_uppercase().contains("JOIN"));
    }
}
