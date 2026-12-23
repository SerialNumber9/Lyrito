"""Standardized security tier tagging, official-vendor tagging, and 12-category classifier for Lyrito audits."""
import re

OFFICIAL_VENDOR_ORGS = {
    "google", "google-gemini", "google-deepmind", "googleworkspace", "googlecloudplatform",
    "googlemaps", "google-antigravity", "google-health-api", "chromedevtools",
    "microsoft", "github", "anthropics", "nvidia", "cloudflare", "aws-samples",
    "huggingface", "docker", "elastic", "clickhouse", "mongodb", "mongodb-js",
    "atlassian", "getsentry", "upstash", "vercel-labs", "supabase", "expo",
    "obsidianmd", "langchain-ai", "duckdb", "planetscale", "bytebase", "grafana",
    "dbt-labs", "firebase", "n8n-io", "forcedotcom", "salesforcelabs", "kotlin",
    "alibaba", "baidu-netdisk", "volcengine", "zai-org", "minimax-ai", "amd",
    "epicgames", "gradle", "sap", "uipath", "dynatrace", "splunk", "confluentinc",
    "jfrog", "wandb", "esri", "virustotal", "box", "zapier", "jpmorgan-payments",
    "crowdstrike", "firecrawl", "exa-labs", "tavily-ai", "apify", "greensock",
    "builderio", "meta-quest", "timescale", "cesiumgs", "qdrant", "weaviate",
    "astronomer", "datarobot-oss", "carbon-design-system", "opensearch-project",
    "convex", "getstream", "bioconductor", "wagtail", "litestar-org", "lingui",
    "i18next", "antvis", "analogjs", "vuejs-ai", "okx", "meitu", "mobbin",
}

CATEGORY_RULES = [
    ("frontend-design", re.compile(r"\b(react|vue|next\.?js|angular|svelte|css|tailwind|figma|ui|ux|a11y|accessibility|gsap|animation|design|shadcn|frontend)\b", re.I)),
    ("data-analytics", re.compile(r"\b(sql|postgres|sqlite|duckdb|clickhouse|mongodb|dbt|database|analytics|csv|excel|chart|visualization|bi|data-engineering|snowflake)\b", re.I)),
    ("devops-cloud", re.compile(r"\b(docker|kubernetes|k8s|cloudflare|aws|azure|gcp|cloud|ci/cd|terraform|devops|grafana|opentelemetry|zabbix|dynatrace|deploy|linux|shell)\b", re.I)),
    ("ai-agents-llm", re.compile(r"\b(agent|llm|mcp|prompt|context-engineering|rag|eval|harness|codex|claude|gemini|openai|vector|qdrant|weaviate|langchain|skill)\b", re.I)),
    ("research-writing", re.compile(r"\b(arxiv|paper|research|literature|obsidian|markdown|docs|documentation|writing|blog|adr|slides|pdf|ppt|science)\b", re.I)),
    ("marketing-growth", re.compile(r"\b(seo|geo|aeo|marketing|social|youtube|linkedin|instagram|xiaohongshu|tiktok|ads|outreach|growth|affiliate|email-marketing)\b", re.I)),
    ("media-creative", re.compile(r"\b(ffmpeg|video|audio|image|photo|aseprite|three\.?js|3d|blender|unreal|godot|motion|game|film|creative)\b", re.I)),
    ("business-ops", re.compile(r"\b(erp|crm|odoo|sap|sales|commerce|shopify|stripe|invoice|order|shipping|legal|privacy|hr|finance|gtm)\b", re.I)),
    ("security-audit", re.compile(r"\b(security|audit|dfir|virustotal|vulnerability|compliance|defense|lint|guard|scanner)\b", re.I)),
    ("hardware-iot", re.compile(r"\b(esp32|robot|ros|hardware|cad|mechanical|iot|embedded|firmware|serial)\b", re.I)),
    ("productivity-files", re.compile(r"\b(calendar|meeting|second-brain|notes|file|folder|translate|i18n|wiki|todo|habit|productivity)\b", re.I)),
    ("dev-engineering", re.compile(r"\b(git|tdd|test|debug|review|refactor|code|golang|rust|python|java|typescript|swift|kotlin|php|dotnet|django|api|sdk|cli)\b", re.I)),
]


def is_official_vendor(owner_login: str, owner_type: str = "Organization") -> bool:
    return owner_type == "Organization" and owner_login.strip().lower() in OFFICIAL_VENDOR_ORGS


def classify_category(text: str) -> str:
    for cat, pat in CATEGORY_RULES:
        if pat.search(text or ""):
            return cat
    return "dev-engineering"


def assign_security_tier(kind: str, *, scan_status: str = "PASS", warn_count: int = 0,
                         script_risk: str | None = None, verdict: str | None = None,
                         unpinned_stdio: bool | None = None, runtime_level: str | None = None) -> tuple[str, list[str]]:
    """Assign security tier strictly based on content and behavior, completely independent of source/vendor."""
    if kind == "mcp":
        if scan_status == "BLOCK" or (verdict and "BLOCK" in verdict):
            return "M4-BLOCK-REJECT", ["security:block", "format:mcp"]
        if scan_status != "PASS" or warn_count > 0 or (verdict and "WARN" in verdict):
            return "M3-WARN-REVIEW", ["security:warn", "format:mcp"]
        if verdict == "PASS_REMOTE_HTTPS":
            return "M0-REMOTE-HTTPS", ["security:remote-https", "format:mcp"]
        if verdict != "PASS_LOCAL_STDIO" or type(unpinned_stdio) is not bool:
            return "M3-WARN-REVIEW", ["security:warn", "format:mcp"]
        if unpinned_stdio:
            return "M2-STDIO-UNPINNED", ["security:stdio-unpinned", "format:mcp"]
        return "M1-STDIO-PINNED", ["security:stdio-pinned", "format:mcp"]

    if kind == "plugin":
        if scan_status == "BLOCK" or (verdict and "BLOCK" in verdict):
            return "P4-BLOCK-REJECT", ["security:block", "format:plugin"]
        if scan_status != "PASS" or warn_count > 0 or (verdict and "WARN" in verdict) or verdict == "REVIEW_PASS":
            return "P3-WARN-REVIEW", ["security:warn", "format:plugin"]
        if runtime_level == "sensitive":
            return "P2-PLUGIN-SENSITIVE-RUNTIME", ["security:plugin-sensitive", "format:plugin"]
        if runtime_level == "low":
            return "P1-PLUGIN-LOW-RUNTIME", ["security:plugin-low", "format:plugin"]
        if runtime_level != "docs":
            return "P3-WARN-REVIEW", ["security:warn", "format:plugin"]
        return "P0-MANIFEST-DOCS-ONLY", ["security:plugin-clean", "format:plugin"]

    # Skill (skill_doc / skill_script)
    if scan_status == "BLOCK" or (verdict and "BLOCK" in verdict):
        return "S4-BLOCK-REJECT", ["security:block"]
    if scan_status != "PASS" or warn_count > 0 or (verdict and "WARN" in verdict):
        return "S3-WARN-REVIEW", ["security:warn"]
    if kind == "skill_doc":
        return "S0-VERIFIED-CLEAN", ["security:clean", "format:skill-doc"]
    if kind == "skill_script":
        if script_risk == "sensitive":
            return "S2-SCRIPT-SENSITIVE", ["security:script-sensitive", "format:skill-script"]
        if script_risk != "low":
            return "S3-WARN-REVIEW", ["security:warn"]
        return "S1-SCRIPT-LOW", ["security:script-low", "format:skill-script"]
    return "S3-WARN-REVIEW", ["security:unknown"]


def tag_audit_record(record: dict, kind: str) -> dict:
    full_name = record.get("full_name") or ""
    owner = full_name.split("/")[0] if "/" in full_name else record.get("owner_login", "")
    owner_type = record.get("owner_type", "Organization" if owner.lower() in OFFICIAL_VENDOR_ORGS else "User")
    official = is_official_vendor(owner, owner_type)
    runtime_level = record.get("runtime_level")
    if record.get("risk") == "sensitive":
        runtime_level = "sensitive"
    from registry.script_review import notice
    review = notice(record.get("repo_url"), record.get("version_digest")) if kind == "skill_script" else None
    clean_batch = (kind == "skill_doc" and record.get("pass_count", 0)
                   and record.get("pass_count") == record.get("total_skill_md")
                   and record.get("warn_or_block") == 0)
    status = record.get("scan_status", "PASS" if clean_batch or str(record.get("verdict")).startswith("PASS") else "WARN")
    if record.get("needs_reverify") and status != "BLOCK":
        status = "WARN"
    if record.get("block_count"):
        status = "BLOCK"
    tier, tags = assign_security_tier(
        kind,
        scan_status=status,
        unpinned_stdio=record.get("unpinned_stdio"),
        warn_count=record.get("warn_or_block") or record.get("warn_count") or 0,
        script_risk=review["risk"] if review else None,
        verdict=record.get("verdict"),
        runtime_level=runtime_level,
    )
    if official:
        tags.append("official-vendor")
    text = " ".join([
        full_name,
        str(record.get("description") or ""),
        " ".join(record.get("pass_sample") or []),
        str(record.get("plugin_name") or ""),
    ])
    category = classify_category(text)
    tags.append(f"category:{category}")
    return {
        **record,
        "security_tier": tier,
        "official_vendor": official,
        "category": category,
        "tags": tags,
    }
