use ch_smart_proxy::rewrite::maybe_rewrite;
use ch_smart_proxy::rewrite::rules::MetabaseDimSearchRule;
use rstest::rstest;
use sqlparser::{dialect::ClickHouseDialect, parser::Parser};
use std::path::PathBuf;

fn normalize_sql(sql: &str) -> String {
    Parser::parse_sql(&ClickHouseDialect {}, sql)
        .unwrap_or_else(|e| panic!("failed to parse SQL: {e}\n---\n{sql}"))
        .into_iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>()
        .join("; ")
}

#[rstest]
fn metabase_dim_search_test(
    #[files("tests/sql/rules/metabase_dim_search/*.input.sql")] input_path: PathBuf,
) {
    let input_file_name =
        input_path.file_name().expect("cannot extract input file name").to_string_lossy();

    let query_name = input_file_name.split(".").next().expect("cannot extract input query name");

    let output_path = input_path.clone().with_file_name(format!("{query_name}.output.sql"));

    let input = std::fs::read_to_string(&input_path).expect("failed to read input file");
    let expected = std::fs::read_to_string(&output_path).expect("failed to read output file");

    let rules: Vec<Box<dyn ch_smart_proxy::rewrite::RewriteRule>> =
        vec![Box::new(MetabaseDimSearchRule::new())];

    let (result, matched_rule) = maybe_rewrite(&input, &rules);

    assert!(matched_rule.is_some(), "expected a rule to match for {query_name}, but none did");

    assert_eq!(
        normalize_sql(&result),
        normalize_sql(&expected),
        "rewrite of {query_name} does not match expected output"
    );
}
