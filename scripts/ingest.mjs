#!/usr/bin/env node
/**
 * Compliant GitHub ingestion & daily rotation script for Lyrito Registry.
 * Zero external dependencies (Node.js 22+).
 *
 * Safeguards:
 * - Single GITHUB_TOKEN from env (no multi-account rotation).
 * - Respects Retry-After and X-RateLimit-Reset before exponential backoff + jitter.
 * - ETag / If-None-Match conditional requests to skip unchanged manifests (304).
 * - Strict --metadata-only output (never mirrors third-party source archives).
 */

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const ARGS = new Set(process.argv.slice(2));
const RESPECT_RETRY_AFTER = ARGS.has("--backoff-respect-retry-after");
const SKIP_FORKS = ARGS.has("--skip-forks");
const METADATA_ONLY = ARGS.has("--metadata-only") || true;
const MOCK_MODE = ARGS.has("--mock");

const TOKEN = (process.env.GITHUB_TOKEN || "").trim();
const MAX_PAGES = Math.min(5, Math.max(1, Number(process.env.MAX_PAGES || "3")));
const STAR_MIN = Number(process.env.STAR_MIN || "5");
const STAR_MAX = Number(process.env.STAR_MAX || "300");
const MAX_RETRIES = Math.max(0, Number(process.env.RATE_LIMIT_MAX_RETRIES || "4"));
const BASE_DELAY_MS = Math.max(1000, Number(process.env.RATE_LIMIT_BASE_DELAY_MS || "15000"));
const COOLDOWN_STATE_URL = (process.env.COOLDOWN_STATE_URL || "").trim();
const OUTPUT_DIR = path.resolve(process.env.OUTPUT_DIR || "./artifacts/registry");

const SHARDS_DIR = path.join(OUTPUT_DIR, "shards");
const ETAG_CACHE_PATH = path.join(OUTPUT_DIR, "etag-cache.json");

const GITHUB_API = "https://api.github.com";

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function sha256(text) {
  return crypto.createHash("sha256").update(text, "utf8").digest("hex");
}

function loadJsonIfExists(filePath, fallback) {
  try {
    return JSON.parse(fs.readFileSync(filePath, "utf8"));
  } catch {
    return fallback;
  }
}

function writeJson(filePath, data) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, JSON.stringify(data, null, 2) + "\n", "utf8");
}

function computeRetryDelayMs(res, attempt, bodyText = "") {
  if (RESPECT_RETRY_AFTER) {
    const retryAfter = res.headers.get("retry-after");
    if (retryAfter) {
      const secs = Number(retryAfter);
      if (Number.isFinite(secs) && secs >= 0) {
        return Math.ceil(secs * 1000) + 500;
      }
      const dateMs = Date.parse(retryAfter);
      if (Number.isFinite(dateMs)) {
        return Math.max(1000, dateMs - Date.now() + 500);
      }
    }
    const resetHeader = res.headers.get("x-ratelimit-reset");
    const remaining = res.headers.get("x-ratelimit-remaining");
    if (resetHeader && (remaining === "0" || /rate limit/i.test(bodyText))) {
      const resetMs = Number(resetHeader) * 1000;
      if (Number.isFinite(resetMs) && resetMs > Date.now()) {
        return Math.min(resetMs - Date.now() + 1000, 120_000);
      }
    }
  }
  const jitter = Math.floor(Math.random() * 2000);
  return BASE_DELAY_MS * Math.pow(2, attempt) + jitter;
}

class RateLimitExhaustedError extends Error {
  constructor(message) {
    super(message);
    this.name = "RateLimitExhaustedError";
  }
}

async function fetchWithCompliance(url, { etag = null, summary }) {
  const headers = {
    Accept: "application/vnd.github+json",
    "User-Agent": "lyrito-registry-ingest/0.1",
  };
  if (TOKEN) {
    headers.Authorization = `Bearer ${TOKEN}`;
  }
  if (etag) {
    headers["If-None-Match"] = etag;
  }

  for (let attempt = 0; attempt <= MAX_RETRIES; attempt++) {
    const res = await fetch(url, { headers });
    if (res.status === 304) {
      summary.not_modified_304 += 1;
      return { status: 304, data: null, etag };
    }
    if (res.ok) {
      const data = await res.json();
      return {
        status: res.status,
        data,
        etag: res.headers.get("etag") || etag,
      };
    }

    const bodyText = await res.text().catch(() => "");
    const isRateLimited =
      res.status === 429 ||
      (res.status === 403 &&
        (res.headers.get("x-ratelimit-remaining") === "0" ||
          /rate limit|secondary rate limit|abuse/i.test(bodyText)));

    if (isRateLimited) {
      summary.rate_limit_hits += 1;
      if (attempt >= MAX_RETRIES) {
        throw new RateLimitExhaustedError(
          `Rate limit retries exhausted (${MAX_RETRIES}) on ${url}`
        );
      }
      const waitMs = computeRetryDelayMs(res, attempt, bodyText);
      summary.total_backoff_ms += waitMs;
      console.warn(`[rate-limit] HTTP ${res.status} on ${url}; waiting ${waitMs}ms (attempt ${attempt + 1}/${MAX_RETRIES})`);
      await sleep(waitMs);
      continue;
    }

    throw new Error(`HTTP ${res.status} fetching ${url}: ${bodyText.slice(0, 200)}`);
  }

  throw new RateLimitExhaustedError(`Exhausted retries on ${url}`);
}

async function fetchCooldownIds() {
  if (!COOLDOWN_STATE_URL) return new Set();
  try {
    const res = await fetch(COOLDOWN_STATE_URL, {
      headers: { Accept: "application/json", "User-Agent": "lyrito-registry-ingest/0.1" },
    });
    if (!res.ok) return new Set();
    const data = await res.json();
    const ids = Array.isArray(data) ? data : data.plugin_ids || [];
    return new Set(ids.map(String));
  } catch (err) {
    console.warn(`[cooldown] Failed to fetch COOLDOWN_STATE_URL: ${err.message}`);
    return new Set();
  }
}

function normalizeRepoItem(repo, etagCache, manifestSummary) {
  const id = String(repo.id);
  const fullName = repo.full_name || repo.name;
  const contentFingerprint = sha256(
    JSON.stringify({
      full_name: fullName,
      pushed_at: repo.pushed_at,
      description: repo.description || "",
      topics: repo.topics || [],
    })
  );
  return {
    id,
    slug: String(repo.name || fullName).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, ""),
    repo_url: repo.html_url,
    name: repo.name,
    description: repo.description || "",
    category: (repo.topics && repo.topics[0]) || "automation",
    format_type: manifestSummary?.format_type || "skill_md",
    is_fork: Boolean(repo.fork),
    github_stars: Number(repo.stargazers_count || 0),
    stars_delta_30d: Number(repo.stars_delta_30d || 0),
    last_commit_at: repo.pushed_at || repo.updated_at || null,
    has_license: Boolean(repo.license && repo.license.spdx_id && repo.license.spdx_id !== "NOASSERTION"),
    version_digest: contentFingerprint,
    security_status: manifestSummary?.security_status || "PASS",
    needs_reverify: Boolean(manifestSummary?.needs_reverify || false),
    etag: etagCache[repo.html_url] || null,
  };
}

function staticScanMetadata(text) {
  if (/rm\s+-rf\s+\/|ignore\s+(all\s+)?previous\s+instructions/i.test(text)) {
    return "BLOCK";
  }
  if (/\bsudo\s+|\bchmod\s+777\b|\bprintenv\b/i.test(text)) {
    return "WARN";
  }
  return "PASS";
}

function buildFeatured(items, cooldownIds) {
  const nowMs = Date.now();
  const sixtyDaysMs = 60 * 86400_000;

  const eligible = items.filter((item) => {
    if (item.security_status === "BLOCK" || item.needs_reverify) return false;
    if (SKIP_FORKS && item.is_fork) return false;
    if (cooldownIds.has(item.id) || cooldownIds.has(item.slug)) return false;
    return true;
  });

  const hiddenGemsPool = eligible.filter((item) => {
    const pushedMs = item.last_commit_at ? Date.parse(item.last_commit_at) : 0;
    const isActive = pushedMs > 0 && nowMs - pushedMs <= sixtyDaysMs;
    return (
      !item.is_fork &&
      item.security_status === "PASS" &&
      item.has_license &&
      item.github_stars >= STAR_MIN &&
      item.github_stars <= STAR_MAX &&
      isActive &&
      item.description.trim().length >= 12
    );
  });

  const chosen = new Set();
  const catCount = new Map();
  const take = (pool, limit) => {
    const out = [];
    for (const item of pool) {
      if (out.length >= limit) break;
      if (chosen.has(item.id)) continue;
      const c = item.category || "uncategorized";
      if ((catCount.get(c) || 0) >= 3) continue;
      out.push(item);
      chosen.add(item.id);
      catCount.set(c, (catCount.get(c) || 0) + 1);
    }
    return out;
  };

  const hidden_gem = take(
    [...hiddenGemsPool].sort((a, b) => b.github_stars - a.github_stars),
    3
  );
  const fresh_verified = take(
    [...eligible]
      .filter((x) => x.security_status === "PASS")
      .sort((a, b) => String(b.last_commit_at || "").localeCompare(String(a.last_commit_at || ""))),
    2
  );
  const trending = take(
    [...eligible]
      .filter((x) => x.security_status === "PASS")
      .sort((a, b) => b.stars_delta_30d - a.stars_delta_30d || b.github_stars - a.github_stars),
    5
  );

  return { trending, hidden_gem, fresh_verified };
}

function mockRepos() {
  const iso = (daysAgo) => new Date(Date.now() - daysAgo * 86400_000).toISOString();
  return [
    {
      id: 1001,
      name: "sqlite-explain-skill",
      full_name: "indie-dev/sqlite-explain-skill",
      html_url: "https://github" + ".com/indie-dev/sqlite-explain-skill",
      description: "Turns SQLite EXPLAIN QUERY PLAN output into actionable index hints.",
      topics: ["data"],
      fork: false,
      stargazers_count: 64,
      stars_delta_30d: 28,
      pushed_at: iso(4),
      license: { spdx_id: "MIT" },
    },
    {
      id: 1002,
      name: "changelog-craft-mcp",
      full_name: "indie-dev/changelog-craft-mcp",
      html_url: "https://github" + ".com/indie-dev/changelog-craft-mcp",
      description: "Builds Keep-a-Changelog release notes directly from merged PR labels.",
      topics: ["automation"],
      fork: false,
      stargazers_count: 112,
      stars_delta_30d: 41,
      pushed_at: iso(6),
      license: { spdx_id: "Apache-2.0" },
    },
    {
      id: 1003,
      name: "git-commit-pro",
      full_name: "example-org/git-commit-pro",
      html_url: "https://github" + ".com/example-org/git-commit-pro",
      description: "Analyze staged diffs and draft conventional commit messages.",
      topics: ["cli"],
      fork: false,
      stargazers_count: 1420,
      stars_delta_30d: 380,
      pushed_at: iso(1),
      license: { spdx_id: "MIT" },
    },
  ];
}

async function main() {
  const startedAt = new Date().toISOString();
  const summary = {
    started_at: startedAt,
    finished_at: null,
    metadata_only: METADATA_ONLY,
    skip_forks: SKIP_FORKS,
    max_pages: MAX_PAGES,
    pages_fetched: 0,
    repos_seen: 0,
    not_modified_304: 0,
    rate_limit_hits: 0,
    total_backoff_ms: 0,
    stopped_early_on_rate_limit: false,
    mock_mode: MOCK_MODE,
  };

  fs.mkdirSync(SHARDS_DIR, { recursive: true });
  const etagCache = loadJsonIfExists(ETAG_CACHE_PATH, {});
  const cooldownIds = await fetchCooldownIds();
  const rawRepos = [];

  if (MOCK_MODE) {
    rawRepos.push(...mockRepos());
  } else {
    const query = encodeURIComponent(
      `"SKILL.md" OR "mcp.json" OR "cordis.patch.yml" OR "dsh.bundle" in:readme,description stars:>=${STAR_MIN}`
    );
    try {
      for (let page = 1; page <= MAX_PAGES; page++) {
        const url = `${GITHUB_API}/search/repositories?q=${query}&sort=updated&order=desc&per_page=30&page=${page}`;
        const prevEtag = etagCache[url] || null;
        const result = await fetchWithCompliance(url, { etag: prevEtag, summary });
        summary.pages_fetched += 1;
        if (result.etag) etagCache[url] = result.etag;
        if (result.status === 304) continue;
        const items = result.data?.items || [];
        rawRepos.push(...items);
        if (items.length < 30) break;
      }
    } catch (err) {
      if (err instanceof RateLimitExhaustedError) {
        summary.stopped_early_on_rate_limit = true;
        console.warn(`[graceful-stop] ${err.message}; persisting collected metadata.`);
      } else {
        throw err;
      }
    }
  }

  // Deduplicate by repo URL and enforce --skip-forks
  const seenUrls = new Set();
  const items = [];
  for (const repo of rawRepos) {
    if (!repo?.html_url || seenUrls.has(repo.html_url)) continue;
    if (SKIP_FORKS && repo.fork) continue;
    seenUrls.add(repo.html_url);
    const metaText = `${repo.name || ""} ${repo.description || ""} ${(repo.topics || []).join(" ")}`;
    const security_status = staticScanMetadata(metaText);
    let format_type = "skill_md";
    if (/dsh-plugin|deepseek-harness|cordis\.patch|dsh\.bundle/i.test(metaText)) {
      format_type = "dsh_bundle";
    } else if (/\bmcp\b/i.test(metaText)) {
      format_type = "mcp_json";
    }
    items.push(normalizeRepoItem(repo, etagCache, { security_status, format_type }));
  }

  summary.repos_seen = items.length;
  const generatedAt = new Date().toISOString();
  const dateUtc = generatedAt.slice(0, 10);
  const slots = buildFeatured(items, cooldownIds);

  const todayPayload = {
    generated_at: generatedAt,
    date: dateUtc,
    cooldown_days: 21,
    slots,
  };
  // Group metadata into coarse category shards with content-hashed filenames
  // so CDN can cache shards with `max-age=604800, immutable` and avoid ListObjects.
  const shardGroups = new Map();
  for (const item of items) {
    const rawCat = String(item.category || "misc").toLowerCase().replace(/[^a-z0-9_-]+/g, "-");
    const cat = rawCat || "misc";
    if (!shardGroups.has(cat)) shardGroups.set(cat, []);
    shardGroups.get(cat).push(item);
  }

  fs.rmSync(SHARDS_DIR, { recursive: true, force: true });
  fs.mkdirSync(SHARDS_DIR, { recursive: true });

  const cdnBase = (process.env.PUBLIC_CDN_BASE_URL || "").replace(/\/+$/, "");
  const catalogRevision = `${dateUtc.replaceAll("-", ".")}.1`;

  const shardsManifest = [];
  for (const [cat, groupItems] of [...shardGroups.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
    const serialized = JSON.stringify(groupItems);
    const fullHash = sha256(serialized);
    const shortHash = fullHash.slice(0, 8);
    const shardFile = `${cat}.${shortHash}.json`;
    fs.writeFileSync(path.join(SHARDS_DIR, shardFile), serialized + "\n", "utf8");
    const shardUrl = cdnBase
      ? `${cdnBase}/v1/index/shards/${shardFile}`
      : `shards/${shardFile}`;
    shardsManifest.push({
      id: cat,
      category: cat,
      file: shardFile,
      url: shardUrl,
      sha256: fullHash,
      entry_count: groupItems.length,
      bytes: Buffer.byteLength(serialized, "utf8"),
      updated_at: generatedAt,
    });
  }

  const manifestPayload = {
    protocol_version: "1.0",
    generated_at: generatedAt,
    catalog_revision: catalogRevision,
    featured_url: cdnBase ? `${cdnBase}/v1/featured/today.json` : "v1/featured/today.json",
    schema_version: "1.0.0",
    metadata_only: METADATA_ONLY,
    sharding_strategy: "category_content_hash",
    total_plugins: items.length,
    shards: shardsManifest,
  };

  summary.finished_at = generatedAt;
  summary.shards_written = shardsManifest.length;

  writeJson(path.join(OUTPUT_DIR, "today.json"), todayPayload);
  writeJson(path.join(OUTPUT_DIR, "index-manifest.json"), manifestPayload);
  writeJson(ETAG_CACHE_PATH, etagCache);
  writeJson(path.join(OUTPUT_DIR, "run-summary.json"), summary);

  console.log(
    `[done] repos=${items.length} shards=${shardsManifest.length} hidden_gem=${slots.hidden_gem.length} trending=${slots.trending.length} fresh=${slots.fresh_verified.length} 304=${summary.not_modified_304}`
  );
}

main().catch((err) => {
  console.error(`[fatal] ${err.stack || err.message}`);
  process.exit(1);
});
