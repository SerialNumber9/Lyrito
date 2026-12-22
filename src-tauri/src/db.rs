use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::path::Path;

const SCHEMA_SQL: &str = include_str!("../../schema.sql");

pub fn init_db(db_path: &Path) -> Result<Connection, String> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create db dir failed: {e}"))?;
    }
    let conn = Connection::open(db_path).map_err(|e| format!("open sqlite failed: {e}"))?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(|e| format!("pragma failed: {e}"))?;
    conn.execute_batch(SCHEMA_SQL)
        .map_err(|e| format!("init schema failed: {e}"))?;
    Ok(conn)
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let out = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in out {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub fn make_slug(name: &str, repo_url: &str) -> String {
    let base = if !repo_url.is_empty() {
        repo_url
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(name)
            .trim_end_matches(".git")
    } else {
        name
    };
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "plugin".to_string()
    } else {
        trimmed
    }
}
