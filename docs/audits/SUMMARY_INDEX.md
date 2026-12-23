# Lyrito Unified Audit Taxonomy Index

> **Orthogonality Guarantee**: `official-vendor` is strictly a provenance/confidence tag and never alters `S0–S4`, `M0–M4`, or `P0–P4` security tiers.

- **Audit JSON files indexed**: `101`
- **Raw audit records scanned**: `47438`
- **Unique audited repositories (deduplicated by kind + repo)**: `46360`

## 1. Breakdown by Kind
| Kind | Unique Repos |
|------|-------------:|
| `skill` | 26016 |
| `plugin` | 11005 |
| `mcp` | 9339 |

Each repo/format uses the most restrictive historical grade. See [all observations](history/tiers.jsonl) by source file and extraction order (1-based). Historical grades are not version approvals.

## 2. Breakdown by Security Tier (Orthogonal to Provenance)
| Security Tier | Total | Official Vendor | Community |
|---------------|------:|----------------:|----------:|
| `M0-REMOTE-HTTPS` | 2685 | 28 | 2657 |
| `M3-WARN-REVIEW` | 6609 | 45 | 6564 |
| `M4-BLOCK-REJECT` | 45 | 0 | 45 |
| `P3-WARN-REVIEW` | 10969 | 90 | 10879 |
| `P4-BLOCK-REJECT` | 36 | 0 | 36 |
| `S0-VERIFIED-CLEAN` | 15129 | 65 | 15064 |
| `S3-WARN-REVIEW` | 7718 | 94 | 7624 |
| `S4-BLOCK-REJECT` | 3169 | 29 | 3140 |

## 3. Breakdown by 12-Category Taxonomy
| Category | Unique Repos |
|----------|-------------:|
| `ai-agents-llm` | 31080 |
| `dev-engineering` | 7186 |
| `frontend-design` | 4234 |
| `devops-cloud` | 1479 |
| `data-analytics` | 1078 |
| `research-writing` | 478 |
| `media-creative` | 201 |
| `security-audit` | 197 |
| `marketing-growth` | 193 |
| `productivity-files` | 105 |
| `business-ops` | 97 |
| `hardware-iot` | 32 |

## 4. Top Official Vendors (Provenance Tag Only)
| Organization | Unique Repos |
|--------------|-------------:|
| `microsoft` | 52 |
| `aws-samples` | 30 |
| `googlecloudplatform` | 14 |
| `google` | 13 |
| `langchain-ai` | 9 |
| `firecrawl` | 9 |
| `zapier` | 8 |
| `sap` | 8 |
| `github` | 7 |
| `crowdstrike` | 7 |
| `upstash` | 7 |
| `atlassian` | 7 |
| `anthropics` | 6 |
| `volcengine` | 6 |
| `nvidia` | 6 |
| `vercel-labs` | 6 |
| `alibaba` | 6 |
| `timescale` | 6 |
| `supabase` | 5 |
| `builderio` | 5 |
| `elastic` | 5 |
| `getsentry` | 5 |
| `wandb` | 4 |
| `minimax-ai` | 4 |
| `exa-labs` | 4 |
| `cloudflare` | 4 |
| `okx` | 4 |
| `salesforcelabs` | 4 |
| `expo` | 3 |
| `tavily-ai` | 3 |
