//! Baseline checks for the v41 SQLite cache layout before multi-forge
//! migrations introduce host-scoped repository keys and opaque remote ids.

use perch_github::cache::{Cache, SCHEMA_VERSION};
use rusqlite::Connection;

#[test]
fn schema_v41_initializes_all_core_tables_and_records_version() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("cache.db");

    let cache = Cache::open(&db_path, None).unwrap();
    assert_eq!(SCHEMA_VERSION, 41);
    drop(cache);

    let conn = Connection::open(&db_path).unwrap();
    let version: String = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(version, "41");

    let expected_tables = [
        "meta",
        "threads",
        "notification_dismissals",
        "items",
        "comment_threads",
        "comment_messages",
        "discussions",
        "checks",
        "viewed",
        "reveals",
        "runs",
        "run_events",
        "description_rewrites",
        "work_grants",
        "item_activity",
        "item_lsp_trust",
        "repo_lsp_trust",
        "history_subjects",
        "review_snapshots",
        "review_groups",
        "reviewer_attempts",
        "review_findings",
        "review_observations",
        "review_anchor_mappings",
        "finding_audit_entries",
        "review_preferences",
    ];

    for table in expected_tables {
        let found: Option<String> = conn
            .query_row(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .ok();
        assert_eq!(
            found.as_deref(),
            Some(table),
            "expected table `{table}` in schema v41"
        );
    }
}
