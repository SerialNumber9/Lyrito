# Lyrito Unified Audit Taxonomy Index

> **Orthogonality Guarantee**: `official-vendor` is strictly a provenance/confidence tag and never alters `S0–S4`, `M0–M4`, or `P0–P4` security tiers.

- **Audit JSON files indexed**: `98`
- **Raw audit records scanned**: `23364`
- **Unique audited repositories (deduplicated by kind + repo)**: `22286`

## 1. Breakdown by Kind
| Kind | Unique Repos |
|------|-------------:|
| `skill` | 8895 |
| `mcp` | 6915 |
| `plugin` | 6476 |

Each repo/format uses the most restrictive historical grade. See [all observations](history/tiers.jsonl) by source file and extraction order (1-based). Historical grades are not version approvals.

## 2. Breakdown by Security Tier (Orthogonal to Provenance)
| Security Tier | Total | Official Vendor | Community |
|---------------|------:|----------------:|----------:|
| `M0-REMOTE-HTTPS` | 1567 | 13 | 1554 |
| `M3-WARN-REVIEW` | 5323 | 28 | 5295 |
| `M4-BLOCK-REJECT` | 25 | 0 | 25 |
| `P3-WARN-REVIEW` | 6459 | 54 | 6405 |
| `P4-BLOCK-REJECT` | 17 | 0 | 17 |
| `S0-VERIFIED-CLEAN` | 4655 | 24 | 4631 |
| `S3-WARN-REVIEW` | 3009 | 77 | 2932 |
| `S4-BLOCK-REJECT` | 1231 | 14 | 1217 |

## 3. Breakdown by 12-Category Taxonomy
| Category | Unique Repos |
|----------|-------------:|
| `ai-agents-llm` | 12268 |
| `dev-engineering` | 6437 |
| `frontend-design` | 1614 |
| `devops-cloud` | 519 |
| `data-analytics` | 398 |
| `research-writing` | 390 |
| `media-creative` | 174 |
| `marketing-growth` | 163 |
| `security-audit` | 162 |
| `business-ops` | 75 |
| `productivity-files` | 63 |
| `hardware-iot` | 23 |

## 4. Top Official Vendors (Provenance Tag Only)
| Organization | Unique Repos |
|--------------|-------------:|
| `microsoft` | 25 |
| `aws-samples` | 16 |
| `google` | 8 |
| `firecrawl` | 8 |
| `sap` | 8 |
| `atlassian` | 7 |
| `upstash` | 6 |
| `zapier` | 5 |
| `timescale` | 5 |
| `elastic` | 5 |
| `getsentry` | 5 |
| `googlecloudplatform` | 4 |
| `langchain-ai` | 4 |
| `nvidia` | 4 |
| `salesforcelabs` | 3 |
| `mobbin` | 3 |
| `virustotal` | 3 |
| `chromedevtools` | 3 |
| `apify` | 3 |
| `exa-labs` | 3 |
| `bytebase` | 3 |
| `okx` | 3 |
| `crowdstrike` | 3 |
| `grafana` | 3 |
| `cloudflare` | 3 |
| `meta-quest` | 3 |
| `dynatrace` | 3 |
| `vercel-labs` | 3 |
| `litestar-org` | 2 |
| `cesiumgs` | 2 |
