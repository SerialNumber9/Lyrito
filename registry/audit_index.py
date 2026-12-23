"""Retroactive audit indexer and orthogonality validator for docs/audits/*.json."""
from __future__ import annotations

import glob
import json
import os
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

from registry.audit_tags import tag_audit_record

SKIP_FILENAMES = {"SUMMARY_INDEX.json"}


def _infer_owner_full_name(rec: dict[str, Any]) -> str:
    if rec.get("full_name"):
        return str(rec["full_name"]).strip()
    repo_url = str(rec.get("repo_url") or rec.get("url") or "").strip()
    if "github.com/" in repo_url:
        tail = repo_url.split("github.com/", 1)[1].strip("/")
        parts = tail.split("/")
        if len(parts) >= 2:
            return f"{parts[0]}/{parts[1]}"
    if rec.get("owner_login") and rec.get("repo_name"):
        return f"{rec['owner_login']}/{rec['repo_name']}"
    return str(rec.get("name") or rec.get("plugin_name") or "unknown/unknown")


def extract_records_from_payload(payload: Any, filename: str) -> list[tuple[str, dict[str, Any]]]:
    """Extract (kind, record) pairs from any Lyrito audit JSON schema."""
    out: list[tuple[str, dict[str, Any]]] = []
    if isinstance(payload, list):
        kind = "mcp" if "mcp" in filename.lower() else ("plugin" if "plugin" in filename.lower() else "skill_doc")
        for item in payload:
            if isinstance(item, dict):
                out.append((kind, item))
        return out

    if not isinstance(payload, dict):
        return out

    # Explicit MCP & Plugin buckets
    for key in ("mcp", "mcps", "servers"):
        if isinstance(payload.get(key), list):
            for item in payload[key]:
                if isinstance(item, dict):
                    out.append(("mcp", item))

    for key in ("plugins", "plugin"):
        if isinstance(payload.get(key), list):
            for item in payload[key]:
                if isinstance(item, dict):
                    out.append(("plugin", item))

    # Skill buckets (prefer all_audited over recommended if both exist to avoid double-counting within same file)
    skill_list = None
    for key in ("all_audited", "skills", "recommended", "items", "results"):
        if isinstance(payload.get(key), list) and payload[key]:
            skill_list = payload[key]
            break

    if skill_list is not None:
        default_kind = "skill_script" if "script" in filename.lower() else "skill_doc"
        for item in skill_list:
            if isinstance(item, dict):
                kind = default_kind
                if item.get("scripts") or item.get("risk") in ("low", "sensitive"):
                    kind = "skill_script"
                elif item.get("format_type") == "mcp_json":
                    kind = "mcp"
                elif item.get("format_type") == "agent_plugin_v1":
                    kind = "plugin"
                out.append((kind, item))

    return out


def build_audit_index(audits_dir: str | Path, *, ledger=None) -> dict[str, Any]:
    """Scan all audit JSON files, tag orthogonally, deduplicate, and aggregate metrics."""
    audits_path = Path(audits_dir)
    files = sorted(
        f for f in glob.glob(str(audits_path / "*.json"))
        if os.path.basename(f) not in SKIP_FILENAMES
    )

    dedup: dict[tuple[str, str], dict[str, Any]] = {}
    files_processed = 0
    raw_records = 0

    for fpath in files:
        fname = os.path.basename(fpath)
        with open(fpath, encoding="utf-8") as fh:
            payload = json.load(fh)
        files_processed += 1
        extracted = extract_records_from_payload(payload, fname)
        for ordinal, (kind, rec) in enumerate(extracted, 1):
            raw_records += 1
            norm_rec = dict(rec)
            full_name = _infer_owner_full_name(norm_rec)
            norm_rec["full_name"] = full_name
            tagged = tag_audit_record(norm_rec, kind)
            tagged["kind"] = kind
            tagged["source_file"] = fname

            if ledger is not None:
                ledger.append({"file": fname, "ordinal": ordinal, "kind": kind,
                               "repo": full_name, "security_tier": tagged["security_tier"],
                               **{k: rec[k] for k in ("sha", "version_digest", "manifest") if rec.get(k)}})
            kind_group = "skill" if kind.startswith("skill") else kind
            key = (kind_group, full_name.lower())
            prev = dedup.get(key)
            if prev is None or tagged["security_tier"][1] > prev["security_tier"][1]:
                dedup[key] = tagged

    by_kind: Counter[str] = Counter()
    by_tier: Counter[str] = Counter()
    by_category: Counter[str] = Counter()
    by_provenance: Counter[str] = Counter()
    official_by_tier: Counter[str] = Counter()
    community_by_tier: Counter[str] = Counter()
    official_vendors: Counter[str] = Counter()

    for rec in dedup.values():
        kgroup = "skill" if rec["kind"].startswith("skill") else rec["kind"]
        tier = rec["security_tier"]
        cat = rec["category"]
        is_off = bool(rec["official_vendor"])

        by_kind[kgroup] += 1
        by_tier[tier] += 1
        by_category[cat] += 1
        by_provenance["official-vendor" if is_off else "community"] += 1
        if is_off:
            official_by_tier[tier] += 1
            owner = rec["full_name"].split("/")[0].lower()
            official_vendors[owner] += 1
        else:
            community_by_tier[tier] += 1

    return {
        "files_processed": files_processed,
        "raw_records_scanned": raw_records,
        "unique_audited_repos": len(dedup),
        "by_kind": dict(by_kind.most_common()),
        "by_security_tier": dict(sorted(by_tier.items())),
        "by_provenance": dict(by_provenance),
        "official_vendor_by_security_tier": dict(sorted(official_by_tier.items())),
        "community_by_security_tier": dict(sorted(community_by_tier.items())),
        "by_category": dict(by_category.most_common()),
        "top_official_vendors": dict(official_vendors.most_common(30)),
    }


def render_summary_markdown(summary: dict[str, Any]) -> str:
    lines = [
        "# Lyrito Unified Audit Taxonomy Index",
        "",
        "> **Orthogonality Guarantee**: `official-vendor` is strictly a provenance/confidence tag and never alters `S0–S4`, `M0–M4`, or `P0–P4` security tiers.",
        "",
        f"- **Audit JSON files indexed**: `{summary['files_processed']}`",
        f"- **Raw audit records scanned**: `{summary['raw_records_scanned']}`",
        f"- **Unique audited repositories (deduplicated by kind + repo)**: `{summary['unique_audited_repos']}`",
        "",
        "## 1. Breakdown by Kind",
        "| Kind | Unique Repos |",
        "|------|-------------:|",
    ]
    for k, v in summary["by_kind"].items():
        lines.append(f"| `{k}` | {v} |")

    lines.extend([
        "",
        "Each repo/format uses the most restrictive historical grade. See [all observations](history/tiers.jsonl) by source file and extraction order (1-based). Historical grades are not version approvals.",
        "",
        "## 2. Breakdown by Security Tier (Orthogonal to Provenance)",
        "| Security Tier | Total | Official Vendor | Community |",
        "|---------------|------:|----------------:|----------:|",
    ])
    for tier, total in summary["by_security_tier"].items():
        off = summary["official_vendor_by_security_tier"].get(tier, 0)
        comm = summary["community_by_security_tier"].get(tier, 0)
        lines.append(f"| `{tier}` | {total} | {off} | {comm} |")

    lines.extend([
        "",
        "## 3. Breakdown by 12-Category Taxonomy",
        "| Category | Unique Repos |",
        "|----------|-------------:|",
    ])
    for cat, count in summary["by_category"].items():
        lines.append(f"| `{cat}` | {count} |")

    lines.extend([
        "",
        "## 4. Top Official Vendors (Provenance Tag Only)",
        "| Organization | Unique Repos |",
        "|--------------|-------------:|",
    ])
    for org, count in summary["top_official_vendors"].items():
        lines.append(f"| `{org}` | {count} |")

    lines.append("")
    return "\n".join(lines)


if __name__ == "__main__":
    root = Path(__file__).resolve().parent.parent / "docs" / "audits"
    ledger = []
    summary = build_audit_index(root, ledger=ledger)
    history = root / "history"
    history.mkdir(exist_ok=True)
    with (history / "tiers.jsonl").open("w", encoding="utf-8", newline="\n") as out:
        for row in ledger:
            out.write(json.dumps(row, ensure_ascii=False) + "\n")
    (root / "SUMMARY_INDEX.json").write_text(json.dumps(summary, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    (root / "SUMMARY_INDEX.md").write_text(render_summary_markdown(summary), encoding="utf-8")
    print(f"Indexed {summary['files_processed']} files -> {summary['unique_audited_repos']} unique repos.")
