<div align="center">

<img src="web/icon.svg" width="56" alt="">

# Lyrito

### An open-source hub for discovering AI tools

[简体中文](README.md) · **English**

Browse daily picks and hidden gems across skills, plugins and MCP servers. Lyrito checks sources at intake and scans content locally before installation.

Third-party apps can [use Lyrito Registry](#integrate-lyrito-registry) as their own plugin catalog and show Lyrito’s security audit results for each reviewed version.

**[↓ Download for Windows](https://github.com/SerialNumber9/Lyrito/releases/latest/download/Lyrito.exe)** · [Submit your extension](https://github.com/SerialNumber9/Lyrito-Registry/issues/new?template=tool.yml&title=%5BDeveloper%20submission%5D%20) · [Recommend a tool](https://github.com/SerialNumber9/Lyrito-Registry/issues/new?template=tool.yml&title=%5BCommunity%20recommendation%5D%20) · [Quick Start](#quick-start) · [Safety checks](#safety-checks) · [Supported clients](#supported-formats--local-agents) · [Build from source](#build-from-source)

![Tauri 2](https://img.shields.io/badge/Tauri%202-24C8DB?logo=tauri&logoColor=black&style=flat) ![Rust](https://img.shields.io/badge/Rust-242428?logo=rust&logoColor=white&style=flat) ![JavaScript](https://img.shields.io/badge/JavaScript-F7DF1E?logo=javascript&logoColor=black&style=flat) ![SQLite](https://img.shields.io/badge/SQLite-07405E?logo=sqlite&logoColor=white&style=flat) ![Python](https://img.shields.io/badge/Python-3776AB?logo=python&logoColor=white&style=flat)

<img src="docs/storefront.en.gif" width="900" alt="Lyrito opens thinking-pre-mortem from daily picks, shows its source and security checks, then displays hidden gems">

<sub>Hub preview · Browse daily picks → Check the source and scan results → Explore hidden gems</sub>

</div>

## Quick Start

1. [Download the latest Lyrito.exe](https://github.com/SerialNumber9/Lyrito/releases/latest/download/Lyrito.exe) or read the release notes on [GitHub Releases](https://github.com/SerialNumber9/Lyrito/releases/latest).
2. Save `Lyrito.exe` in a permanent folder and double-click it. Windows needs WebView2. No installer or development tools are required.
3. Browse today’s picks or open Settings to see which AI clients Lyrito detected.
4. In the extension list, select your Agent and choose **Official install** on the card. Repositories without an official label show **Upstream install**.

**Official or upstream instructions** come from the extension’s README at the pinned commit. Lyrito lists matching commands for your Agent first. If it finds none in the extension directory, it checks the repository README, which may cover several tools. You can open the source or copy a command. Lyrito never runs these commands automatically.

**Lyrito installation** installs the reviewed version. An upstream command may fetch a different version, so check what it downloads before running it. [Check Agent support](#native-support-by-agent).

If you use MCP, replace the executable in place when updating so its path stays the same.

Installation writes local files. Plugins may need activation, and MCP servers may require configuration or a client restart.

## Submit an extension

[Submit your extension](https://github.com/SerialNumber9/Lyrito-Registry/issues/new?template=tool.yml&title=%5BDeveloper%20submission%5D%20) · [Recommend a tool](https://github.com/SerialNumber9/Lyrito-Registry/issues/new?template=tool.yml&title=%5BCommunity%20recommendation%5D%20)

Submit a Skill, Plugin or MCP server directly on GitHub. Add the project name to the prefilled title, paste the public repository URL in the first field and describe what the tool does in the second. For a monorepo, include the extension's path. Submissions are public. An agent reviews each version before inclusion.

Building a niche tool? Hidden Gems get 30% of daily picks. Projects with as few as 5 GitHub stars can qualify. Submission does not guarantee a listing or a featured spot.

## Integrate Lyrito Registry

Building an AI client, IDE or agent platform? Use [Lyrito Registry](https://github.com/SerialNumber9/Lyrito-Registry) to power your extension browser. Users can search for skills, plugins and MCP servers and see the source, version digest and static security audit results without installing Lyrito.

Install the [Python SDK](https://pypi.org/project/lyrito-registry/) in a Python 3.10+ virtual environment. Node.js 20+ backends also need the [npm adapter](https://www.npmjs.com/package/@lyrito/registry). It calls the Python verifier, so keep the environment active or pass the interpreter path as `python`.

Live queries use your authenticated GitHub CLI. One query verifies the signed catalog, withdrawal feed and quarantine list for the whole batch.

```sh
python -m pip install lyrito-registry
# Node.js backends only
npm install @lyrito/registry

lyrito-lookup --search github --format agent_plugin_v1 --state ../lyrito-state.json
```

```python
from pathlib import Path
from registry.sdk import search, lookup

state = Path("../lyrito-state.json")
rows = search("github", state=state)
if rows:
    print(rows[0]["security_tier"])
```

For an exact check, call `lookup(items, state=state)` with a list of objects containing `repo_url` (pinned to a commit), `version_digest` and `format_type`. Results preserve order. Clear previous labels for `None`, and treat exceptions as verification failures. Pass `snapshot=Path("path/to/snapshot")` to either function for offline use. Create a snapshot with `lyrito-snapshot ../snapshot --signed-catalog`.

Keep the checkpoint in a private writable directory outside the snapshot and reuse it across refreshes. The SDK returns metadata only. Display script permissions and risk from `script_review` when present. Never authorize an installation from unsigned preview cards or a tier alone. Check the actual files and apply your own runtime policy. [Integration examples](https://github.com/SerialNumber9/Lyrito-Registry/tree/main/Integrations)

The audit covers the files Lyrito reviewed. New upstream versions need a fresh review, and remote MCP servers can change their behavior at runtime.

## Key Features

- **Single Core + Dual Shell Architecture + Portable-First Storage**
  - **`lyrito-ui.exe`** (Tauri v2 Desktop App): Browse daily featured picks, switch profiles, review `needs_reverify` diffs in a confirmation modal, and one-click install, enable/pause, or uninstall — with soft light/dark theming and **native multi-language support (`system` / `zh-CN` / `en`)** switched live in Settings.
  - **`lyrito.exe`** (Headless Agent CLI): Designed for automation with default `--json` output, strict exit codes, and safety gates — **no `--force` bypass for security blocks**.
  - Both shells share the Rust core `lyrito_lib` and `StorageRoot` resolver (`--data-dir` > `LYRITO_DATA_DIR` > portable `<exe_dir>/data/` > `%LOCALAPPDATA%\Lyrito\`), sharing `registry/index.sqlite`, `config/settings.json`, `profiles/<name>/skill-lock.json`, cross-process `locks/`, and persistent `logs/circuit-breaker.json`.
- **Static Security Scanning & Anti-Rug-Pull Breaker**
  - `OnceLock`-compiled regex rules covering dangerous shell commands (including Windows PowerShell `iex`/`irm`), exfiltration endpoints, credential file access, and prompt injection patterns (`PASS` / `WARN` / `BLOCK`).
  - Detects `preinstall`/`install`/`postinstall`/`allowBuilds` and `pnpm.onlyBuiltDependencies` in `package.json` — **never executes build scripts automatically** and surfaces warnings explicitly.
  - Remote sync never overwrites local `pinned_digest`; risk escalations flip `needs_reverify = true` and pause the entry until agent review.
- **GitHub Static Shards + 6h TTL / ETag Sync**
  - Homepage fetches a single `today.json`; category shards carry content-hashed filenames (`immutable` caching) so clients never hit GitHub Search directly.
  - Supports a 6-hour local TTL window, `If-None-Match` / `304`, same-origin shard checks, SHA-256 verification, tolerant per-entry parsing, orphan cache pruning, and offline read-only fallback.
- **More reliable ratings and recommendations**
  - Sign in with GitHub to rate an extension. Only the latest valid rating per account and version counts.
  - Each version has its own rating so positive reviews of an older release don’t hide problems in a new one.
  - Ratings from GitHub accounts less than 30 days old carry 25% of the usual weight to limit the impact of mass account creation.
  - The details page shows a confidence level based on the weighted number of reviewers to help you judge how much to rely on the rating.
  - Daily picks rotate to give more hidden gems a chance to be discovered.

Sign in to comment, rate or submit extensions in the app. Sign in with a GitHub device code in Settings to rate a version and optionally leave a short review. Reviews are public on [GitHub Discussions](https://github.com/SerialNumber9/Lyrito-Registry/discussions/1) and snapshots remain in Git history. Only the latest valid rating per account and version counts. Tokens stay in memory. The GitHub App requests read/write access to discussions and starring. Lyrito only stars the project when you click Star.

## Architecture Overview

```text
Agent review → approved versions (packages.json)
  └─ Daily build → candidates/ (unpublished)
       └─ Isolated signing → sources.json + upstream.json + cards.json
            └─ GitHub → Lyrito desktop / CLI / third-party apps

Local Shared StorageRoot (--data-dir > LYRITO_DATA_DIR > <exe_dir>/data/ > OS default)
  ├─ core.meta.json · config/settings.json · profiles/<name>/skill-lock.json
  ├─ registry/{shards/, index.sqlite, installed/} · cache/http/ · locks/ · logs/
  ├─ lyrito_lib  (Rust Core: storage · agents · sync · scanner · feedback · rotator · db)
  ├─ lyrito-ui.exe    (Tauri v2 desktop UI, web/index.html, native i18n)
  └─ lyrito.exe    (headless CLI for humans & AI agents)
```

## Supported Formats & Local Agents

| `format_type` | Manifest | Install / Uninstall Behavior |
| --- | --- | --- |
| `skill_md` | `SKILL.md` | Writes to target Agent `skills/<slug>/` |
| `mcp_json` | `mcp.json` | Writes server entries to the Agent’s user configuration |
| `agent_plugin_v1` | `plugin.json` | Registers a local marketplace or writes the Agent’s native plugin files |
| `dsh_bundle` | `package.json` + `cordis.patch.yml` | Writes to `$DSH_HOME/plugins/<slug>/` and registers in `$DSH_HOME/profiles/<profile>/package.json` (uninstall unregisters with `.bak` backup) |

### Native support by Agent

The desktop app and Rust CLI detect the following Agents. All support Skills. The table lists the default MCP configuration paths and how Lyrito installs reviewed plugins. A dash means Lyrito has no adapter for that format.

| Agent | MCP configuration | Native plugin installation |
| --- | --- | --- |
| Claude Code | `~/.claude.json` | Register a local marketplace and install via `claude` |
| Cursor | `~/.cursor/mcp.json` | `~/.cursor/plugins/local/<slug>/` |
| OpenAI Codex CLI | `~/.codex/config.toml` | Register a local marketplace and install via `codex` |
| Gemini CLI | `~/.gemini/settings.json` | `~/.gemini/extensions/<slug>/` |
| GitHub Copilot | `~/.copilot/mcp-config.json` | — |
| Windsurf | `~/.codeium/windsurf/mcp_config.json` | — |
| Antigravity | `~/.gemini/config/mcp_config.json` | — |
| Qoder CN | `~/.qoder-cn/settings.json` | — |
| Kiro | `~/.kiro/settings/mcp.json` | — |
| Oh My Pi | `~/.omp/agent/mcp.json` | — |
| DeepSeek Harness (DSH) | Selected profile’s `cordis.patch.yml` | DSH bundles |
| Grok Build | — | — |
| Devin Desktop | — | — |
| OpenCode | — | `~/.config/opencode/plugins/<slug>/index.js` |
| Hermes | — | — |

**Try the GitHub plugin in OpenCode.** In Lyrito, select OpenCode and user scope, find the GitHub **Plugin**, click Install and confirm the remote connection. Restart OpenCode and authorize GitHub if prompted. We verified plugin loading on OpenCode 2.6.7. Lyrito leaves `opencode.json` untouched and preserves existing servers with the same name. Restart after uninstalling.

This integration supports reviewed plugins that expose MCP services over Streamable HTTP. Standalone MCP configurations, local commands and arbitrary npm plugins are currently unsupported. For custom config locations, Lyrito checks `OPENCODE_CONFIG_DIR` first, then `$XDG_CONFIG_HOME/opencode`.

**Manage MCP in DeepSeek Harness**　Start the target DSH profile once. Choose DeepSeek Harness in the desktop app and select a profile when installing a reviewed server. In the Rust CLI, run `lyrito install <slug> --agent deepseek_harness --dsh-profile web` or `lyrito uninstall <slug> --agent deepseek_harness --dsh-profile web`. Restart DSH to apply changes.

Lyrito backs up `$DSH_HOME/profiles/<profile>/cordis.patch.yml` and adds an `@deepseek-ai/dsh-mcp-client` entry. It stops on name collisions or manual changes to managed entries. We tested registration and removal of Streamable HTTP and stdio entries with the DSH 0.2.1-rc.2 configuration loader, without connecting to live services. Catalog review and local policy still apply.

**Compare before installing**　The desktop app shows the indexed commit date, local scan date and basic manifest checks. Select **Compare via GitHub CLI** to compare the extension directory with the default branch and see the repository’s latest commit date using your authenticated gh installation. A 180-day-old revision can still belong to an active project. Field checks cannot guarantee runtime compatibility.

Select **Multiple copies only** in the local library to compare paths, link targets and Skill or plugin manifests. Caches and links to the same file do not count as additional copies. MCP comparisons use names and locations only. Lyrito leaves load order and cleanup to you.

MCP and `agent_plugin_v1` installations require user scope. For Codex and Claude Code, install the corresponding CLI and make it available on `PATH`. We tested plugin installation, registration and removal with both CLIs in isolated directories. For Cursor and Gemini CLI, tests cover the generated files only. Loading in the clients still needs verification.

### Use a Skill only in Paseo

Install OpenCode on the Paseo host. In Lyrito, select **Paseo · OpenCode (Lyrito)** and install a Skill. Run `paseo reload`, then start a new **OpenCode (Lyrito)** session in Paseo. Reload after removal too. If you use a custom home, set Lyrito’s `PASEO_HOME` to the same absolute path. The default is `~/.paseo`.

Lyrito stores each Skill in `$PASEO_HOME/lyrito/skills/<slug>/` and lists those paths only in the separate `lyrito-opencode` provider in Paseo’s `config.json`. Removing the last Skill removes that provider. Standalone OpenCode and other agents do not automatically discover these paths. Remove any previously synced global copies through their original installer. This isolates discovery only. It does not restrict file access. External OpenCode servers and base providers with custom `OPENCODE_CONFIG_CONTENT` are unsupported.

To try the same approach manually with Paseo’s built-in `paseo-help`, deselect its global installation first. Put the [Skill folder](https://github.com/getpaseo/paseo/tree/main/skills/paseo-help) outside shared discovery paths. Merge this separate entry into `agents.providers` in Paseo’s `config.json`, replacing the example path with the absolute folder containing `SKILL.md`. Run `paseo reload` and choose **Private OpenCode**. This manual provider is independent of Lyrito’s managed one.

```json
{
  "paseo-private": {
    "extends": "opencode",
    "label": "Private OpenCode",
    "env": {
      "OPENCODE_CONFIG_CONTENT": "{\"skills\":{\"paths\":[\"/home/me/.paseo/skills/paseo-help\"]}}"
    }
  }
}
```

## Safety checks

### What happens when an extension changes?

**Approval covers one version.** If an author adds a script to a previously approved Skill, the new commit needs a fresh [review](docs/source-review.md). Even an official repository gets the same checks.

1. **Review the package.** An agent checks the source, license, requested permissions and full diff without running upstream scripts or accessing the signing key. It records the commit, package path and SHA-256 digests of the main file and attachments in `packages.json`.
2. **Sign in isolation.** An agent can sign and publish routine updates in a separate environment. An unresolved user report of a potentially malicious extension pauses publication for human review.
3. **Recheck published versions.** Every hour, the registry scans all entries and samples one pinned version for comparison with upstream. A failed fetch leaves the check incomplete. A suspended version stays suspended. A fix needs a new digest, review and signature.

### What the skills.sh leaderboard poisoning campaign teaches us

[JFrog’s LeaderboardCoup investigation](https://research.jfrog.com/post/leaderboardcoup-skills-sh-campaign-windows-infostealer/) found that attackers inflated popularity to push malicious Skills up the skills.sh Hot list. Install counts tell you little about bundled files or the commands a Skill asks your agent to run.

**Check the repository, the files and the permissions for the exact version you plan to install.** Two Skills can share a name. A verified source identifies the repository, and even official packages go through the same checks.

### What does Lyrito check before installation?

| Type | What the review covers | What to check before use |
| --- | --- | --- |
| Skill | Compare instructions in `SKILL.md` with bundled files and script behavior. Check for requests to read credentials, send data or bypass safeguards. | Which files can the script read? Where does it send data? |
| Plugin | Check the manifest, startup hooks and requested permissions. Review bundled scripts and MCP connections under their respective rules. | What runs automatically when the plugin starts? |
| MCP | For HTTPS, check the endpoint, headers and tool permissions. For local stdio, inspect the startup command, arguments and dependency versions. | “Configuration checked” covers the connection settings. The remote service can change independently. |

**A script can pass [version-specific review](docs/source-review.md#skill-脚本审核).** Cards flag “Contains scripts. Use with caution.” and list the scripts and their purpose. “Reviewed · Low risk” can apply to a script that only processes files you select locally. “Reviewed · Sensitive access” requires explicit disclosure in `SKILL.md` and a review of necessity, data scope, destination and user consent. Undisclosed sensitive access fails review. Bundled archives remain unsupported.

Lyrito checks the source, commit, package digest and script list at ingestion and again during managed installation. An upstream command may fetch a different version. Review grants no runtime permissions and cannot guarantee future behavior. See [Skill distribution risks](docs/skills-sh-audit.md) and [MCP security](docs/mcp-security.md).

### Remote MCP endpoint attribution

**Check where your requests will go before you install.** Since [v0.1.17](https://github.com/SerialNumber9/Lyrito/releases/tag/v0.1.17), extension cards show a summary of [MCPOrigin](https://mcporigin.dev/) attribution. Open the extension details or the installation prompt to check the full URL and the observation date when available. A different path on the same host does not inherit the original endpoint’s label.

- **First-party service** means MCPOrigin found evidence linking that endpoint to the organization shown. **No MCPOrigin record** means the lookup found no entry for that address. It says nothing about risk.
- **Configuration review** is a separate check that Lyrito performs for each version. The desktop app matches the [public attribution feed](https://serialnumber9.github.io/Lyrito-Registry/mcp-origin.json) by package digest, server name and exact URL. This unsigned feed is informational. It cannot authorize installation or guarantee how a remote service will behave.

The desktop app downloads the public feed and matches it locally. It never sends your custom endpoints, request headers or credentials to MCPOrigin.

### Repository checks

- **Source checked** means the collector matched GitHub repository and owner IDs. Each entry records a commit, path and content digest. A transfer or replacement stops publication pending review.
- **Official repository** additionally requires manual organization review and approval of the exact repository in both the client and registry. Current approvals cover [GitHub MCP Server](https://github.com/github/github-mcp-server), [Anthropic Skills](https://github.com/anthropics/skills) and [Microsoft Skills](https://github.com/microsoft/skills).
- **Source unverified** means evidence is missing or inconsistent. These labels rely on the Lyrito catalog and cannot establish individual authorship or guarantee runtime safety. Signature requirements, withdrawals and scans apply independently.

### How to read the audit index

The [audit index](docs/audits/SUMMARY_INDEX.md) groups repositories by type and risk. It includes pending and rejected entries. The `official-vendor` tag identifies a verified source and has no effect on the [audit tier](docs/audit-taxonomy.md).

| Type | 0 | 1 | 2 | 3 | 4 |
| --- | --- | --- | --- | --- | --- |
| Skill | S0 · Docs only, no warnings | S1 · Reviewed low-risk scripts | S2 · Reviewed sensitive access | S3 · Needs review | S4 · Blocked |
| Plugin | P0 · Manifest and docs only | P1 · Low-risk runtime | P2 · Sensitive runtime access | P3 · Needs review | P4 · Blocked |
| MCP | M0 · Remote HTTPS, no warnings | M1 · Pinned local stdio | M2 · Unpinned local stdio | M3 · Needs review | M4 · Blocked |

**Installation depends on the specific package version.** Lyrito requires `PASS`, no pending recheck and no withdrawal. The desktop app and CLI verify paths and recompute file digests before writing. Use `--digest` in the CLI to pin the version you inspected. A static scan cannot cover dependencies downloaded at runtime.

- **Open-source license policy**: all mainstream OSI licenses (MIT, Apache-2.0, AGPL/GPL/LGPL, BSD, MPL-2.0, ISC, CC0) are supported; admission is gated by security and content compliance only.

### Feedback and security reports

- **Skills, plugins, MCP and catalog listings** belong in [Lyrito-Registry](https://github.com/SerialNumber9/Lyrito-Registry/issues/new/choose). [Report vulnerabilities privately](https://github.com/SerialNumber9/Lyrito-Registry/security/advisories/new) · [Tool advisories](https://github.com/SerialNumber9/Lyrito-Registry/security/advisories) · [Withdrawals](https://serialnumber9.github.io/Lyrito-Registry/)
- **Desktop and CLI** issues belong in [Lyrito](https://github.com/SerialNumber9/Lyrito/issues/new/choose). [Report app vulnerabilities privately](https://github.com/SerialNumber9/Lyrito/security/advisories/new).

Open a tool card to find its source, version digest and reporting links. Keep personal files, secrets and vulnerability details out of public issues.

The desktop app checks the withdrawal list at startup and every six hours. It verifies the signature with a built-in public key, rejects older revisions and keeps the last saved list if an update fails. Your local inventory stays on your device.

Open **Settings → Safety checks** to refresh the list or scan local tools without running them. Lyrito blocks new installations of withdrawn versions and warns affected users. Disable any flagged tool in its host app. Running processes do not stop automatically.

File, network and command indicators are estimates based on static checks. MCP checks only cover connection settings. A clean result cannot guarantee runtime safety.

To share policy between the desktop app and Python, point both at the same `LYRITO_DATA_DIR`. Keep `config/security.json` local. Set `require_signed` to true to allow only matching built-in packages and verified publishers. Python publisher verification requires `cryptography`. The desktop app only fetches advisories from Lyrito-Registry using a built-in URL and verification key. See the [feed repository](https://github.com/SerialNumber9/Lyrito-Registry) for the signed format.

## Build from source

### 1. Run the desktop app

These examples use PowerShell on Windows. Install Git, Python 3.10+, Node.js 22 or newer, stable Rust, and the [Windows build tools and WebView2 required by Tauri 2](https://v2.tauri.app/start/prerequisites/).

```powershell
git clone https://github.com/SerialNumber9/Lyrito.git
Set-Location Lyrito
npm install
npm run tauri:dev
```

Open Settings to see detected agents, then browse local skills, plugins, and MCP servers. Expand CLI on a tool card to see its install command.

Run `npm run tauri:build` from the project root to produce a standalone `dist/Lyrito.exe`.

### 2. Test and build the CLI

```powershell
Set-Location (git rev-parse --show-toplevel)
python -m pip install cryptography
python -m registry.catalog
cargo test --manifest-path src-tauri/Cargo.toml
cargo build --release --manifest-path src-tauri/Cargo.toml --bin lyrito
$env:Path = "$(Resolve-Path .\src-tauri\target\release);$env:Path"
lyrito agents --only-detected --json
```

Every desktop release build fetches a fresh offline snapshot. A failed download stops packaging.

### 3. Scheduled catalog

[Lyrito-Registry](https://github.com/SerialNumber9/Lyrito-Registry) builds a candidate catalog from approved versions daily at 22:00 UTC. This scheduled job cannot publish updates. The signing step binds the catalog digest to `sources.json`. The publisher commits `sources.json`, `upstream.json` and `cards.json` together, then downloads all three at that commit to verify the release.

Before accepting an update, the client uses its built-in public key to verify the Ed25519 signature on `sources.json`. It checks expiry, repository and owner IDs, and the catalog digest, and rejects version rollbacks. The desktop checks on startup, skips further checks for six hours after success, and uses the local snapshot offline.

```powershell
python -m pip install cryptography
python -m registry.catalog  # Lyrito-Registry → data/signed-catalog.json
```

### 4. Python Reference MVP (Python 3.10+, cryptography for publisher verification)

```powershell
Set-Location (git rev-parse --show-toplevel)
python -m registry.cli init
python -m registry.cli ingest
python -m registry.cli rotate
python -m registry.cli serve          # Default: 127.0.0.1:8080
```

### Everyday mode tests and packaging

These commands assume Node.js, Python and Chrome. Python skips the browser tests if Playwright is missing. The layout check covers all templates in both languages and color schemes. Add `--touch` to simulate taps and `--manual` to test denied clipboard access.

```powershell
python -m pip install playwright
python -X utf8 -m unittest discover -s tests -v
node --test tests/storefront.test.mjs
python -X utf8 tests/check_layout.py --engine chrome --large
python -X utf8 marketing/preview.py
```

The offline hub preview is written to `marketing/成品/Lyrito.html`. Installing tools requires the desktop app.

## `lyrito` CLI & Exit Codes

```powershell
lyrito storage --json                          # Show resolved StorageRoot mode and path
lyrito breaker status --json                   # Check upstream circuit breaker (or breaker reset)
lyrito agents --only-detected --json
lyrito config set --manifest-url <MANIFEST_URL> --default-profile work --language en --json
lyrito search "sqlite" --security PASS --json
lyrito install sqlite-explain-skill --profile work --agent claude_code --dry-run --json
lyrito install sqlite-explain-skill --profile work --agent claude_code --json --non-interactive
lyrito sync --profile work --json              # 6h TTL + ETag sync (--force-refresh bypasses TTL only)
lyrito scan-local --profile work --json        # Index local skills/ and DSH plugins/
lyrito enable sqlite-explain-skill --off --json
lyrito upgrade sqlite-explain-skill --accept-diff --json
lyrito uninstall sqlite-explain-skill --profile work --agent claude_code --json
lyrito cache status --json
lyrito cache prune --json
lyrito report --digest <VERSION_DIGEST> --runtime claude_code --outcome pass --json
```

Run `uninstall` in the profile that owns the managed install. For older records without a target, supply `--agent` and the original scope (`--scope user` or `--scope project`). Run project-scoped removals from the original project directory. MCP entries merged into other configuration files remain in place.

Stable exit codes:
- `0` — Success (including cached incremental sync)
- `2` — Invalid arguments or profile validation error (does not trip breaker)
- `10` — `BLOCK` security circuit breaker or shard SHA-256 mismatch (**hard stop**)
- `11` — `WARN` or `needs_reverify` (installation paused pending re-review)
- `20` — Lock conflict or unwritable storage dir (reports holder PID/lock; does not trip breaker)
- `30` — Upstream rate-limit / timeout circuit breaker `OPEN` (fast-fail until cooldown expires)

See [skills/lyrito/SKILL.md](skills/lyrito/SKILL.md) for Agent-facing usage rules.

## Project Structure

```text
Lyrito/
├── schema.sql                            # PostgreSQL / SQLite DDL
├── scripts/
│   ├── ingest.mjs                        # Node 22+ ingestion & shard generator
│   └── gen-icons.mjs                     # Zero-dep PNG/ICO icon generator
├── src-tauri/                            # Rust core (lyrito_lib) + lyrito-ui + lyrito
├── web/index.html                        # Desktop & fallback Web UI
├── web/daybook.js                        # Everyday tasks, search and recommendations
├── web/storefront.js                     # Extension filtering and ranking
├── marketing/preview.py                  # Build the offline hub preview
├── skills/lyrito/SKILL.md              # Agent skill guide for lyrito
├── registry/                             # Python 3.10+ zero-dep reference MVP
└── tests/                                # Unit and browser regression tests
```

## Documentation

- [skills/lyrito/SKILL.md](skills/lyrito/SKILL.md) — Safe Agent usage guide for `lyrito`
