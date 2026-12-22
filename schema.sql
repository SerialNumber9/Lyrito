-- Unified AI Agent Skill & Plugin Registry
-- PostgreSQL / SQLite compatible schema (MVP core tables)

CREATE TABLE IF NOT EXISTS plugins (
  id              TEXT PRIMARY KEY,
  slug            TEXT UNIQUE NOT NULL,
  repo_url        TEXT UNIQUE NOT NULL,
  name            TEXT NOT NULL,
  description     TEXT,
  category        TEXT,                  -- cli, data, frontend, security, automation...
  format_type     TEXT NOT NULL,         -- skill_md, mcp_json, agent_plugin_v1
  is_fork         INTEGER DEFAULT 0,
  canonical_id    TEXT REFERENCES plugins(id), -- 去重归并的主干ID
  github_stars    INTEGER DEFAULT 0,
  stars_delta_30d INTEGER DEFAULT 0,
  last_commit_at  TEXT,                  -- ISO-8601 UTC timestamp
  has_license     INTEGER DEFAULT 0,
  doc_completeness REAL DEFAULT 0.0,     -- 0.0 ~ 1.0
  created_at      TEXT DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS plugin_versions (
  id              TEXT PRIMARY KEY,
  plugin_id       TEXT REFERENCES plugins(id) NOT NULL,
  version_digest  TEXT NOT NULL,         -- 内容 SHA-256
  manifest_json   TEXT NOT NULL,         -- JSON string (JSONB on PostgreSQL)
  raw_content     TEXT NOT NULL DEFAULT '',
  simhash         TEXT,                  -- 64-bit hex SimHash for dedup
  security_status TEXT NOT NULL,         -- PASS | WARN | BLOCK
  security_notes  TEXT,                  -- JSON array of findings
  needs_reverify  INTEGER DEFAULT 0,     -- 高风险 diff 熔断标记
  scanned_at      TEXT DEFAULT CURRENT_TIMESTAMP,
  UNIQUE(plugin_id, version_digest)
);

CREATE TABLE IF NOT EXISTS feedback_events (
  id              TEXT PRIMARY KEY,
  version_id      TEXT REFERENCES plugin_versions(id) NOT NULL,
  client_runtime  TEXT NOT NULL,         -- claude_code, cursor, codex, copilot...
  sandbox_level   TEXT,                  -- local, container, restricted
  outcome         TEXT NOT NULL,         -- pass | fail
  fail_reason     TEXT,                  -- permission_error | hallucination | missing_dependency | outdated_docs | other
  voter_tier      TEXT NOT NULL,         -- anon | github_verified
  voter_id        TEXT,                  -- hashed IP or GitHub handle for rate limit
  weight          REAL NOT NULL,         -- 0.1 (anon) ~ 1.0 (verified)
  created_at      TEXT DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS daily_featured (
  featured_date   TEXT NOT NULL,         -- YYYY-MM-DD
  slot_type       TEXT NOT NULL,         -- trending | hidden_gem | fresh_verified
  plugin_id       TEXT REFERENCES plugins(id) NOT NULL,
  score           REAL NOT NULL,
  PRIMARY KEY(featured_date, plugin_id)
);

CREATE INDEX IF NOT EXISTS idx_plugins_canonical ON plugins(canonical_id);
CREATE INDEX IF NOT EXISTS idx_plugins_category ON plugins(category);
CREATE INDEX IF NOT EXISTS idx_versions_plugin_scanned ON plugin_versions(plugin_id, scanned_at DESC);
CREATE INDEX IF NOT EXISTS idx_feedback_version ON feedback_events(version_id);
CREATE INDEX IF NOT EXISTS idx_featured_date ON daily_featured(featured_date);
