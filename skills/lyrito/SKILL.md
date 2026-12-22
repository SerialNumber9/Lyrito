---
name: lyrito-registry-cli
description: Safely discover, inspect, sync, manage cache/profiles, and install AI Agent skills/MCP/DSH plugins using lyrito with strict security gates and profile lockfiles.
category: cli
---

# Using `lyrito` Safely as an AI Agent

Always pass `--json --non-interactive` when invoking `lyrito`. Never attempt to bypass security gates.

## 1. Discover & Inspect Before Installing
```bash
lyrito storage --json
lyrito breaker status --json
lyrito agents --only-detected --json
lyrito profiles --json
lyrito search "sqlite" --security PASS --json
lyrito inspect sqlite-explain-skill --json
```
Use `--data-dir <path>` before any subcommand to isolate CI/test runs from the default `StorageRoot`.

## 2. Dry-Run Before Writing to Any Agent Directory
```bash
lyrito install sqlite-explain-skill --profile work --agent claude_code --dry-run --json
```
Review `files_to_write`, `target_skills_dir`, and `target_mcp_config` before executing the real install.

## 3. Install (Auto-Allowed Only for `PASS` and `!needs_reverify`)
```bash
lyrito install sqlite-explain-skill --profile work --agent claude_code --json --non-interactive
```
Check the JSON response for:
- `restart_required: true`: Tell the user to restart the target Agent (common for `dsh_bundle`, `agent_plugin_v1`, and merged `mcp_json`).
- `build_script_warnings`: Surface any detected `preinstall`/`install`/`postinstall`/`allowBuilds` declarations to the user (Lyrito never executes them automatically).

## 4. Sync, Config, Profiles, Enable/Pause & Cache Hygiene
```bash
# Shared config (language: system | zh-CN | en)
lyrito config show --json
lyrito config set --manifest-url <MANIFEST_URL> --default-profile work --language zh-CN --json

# 6h TTL-aware ETag incremental sync (add --force-refresh to bypass ONLY the 6h TTL, never security gates)
lyrito sync --profile work --json

# Discover unmanaged local skills/ and DSH plugins/
lyrito scan-local --profile work --json

# Enable or pause an entry in skill-lock.json (refuses BLOCK / needs_reverify)
lyrito enable sqlite-explain-skill --profile work --json
lyrito enable sqlite-explain-skill --off --profile work --json

# Inspect or prune orphaned cached shards
lyrito cache status --json
lyrito cache prune --json
```

## 5. Mandatory Exit Code Handling
- `0`: Completed cleanly (including cached incremental sync). After using the installed plugin, submit 1-second feedback:
  ```bash
  lyrito report --digest <VERSION_DIGEST> --runtime claude_code --outcome pass --json
  ```
- `2`: Invalid arguments or profile validation error. Fix the invocation (does not trip the network breaker).
- `10` (`BLOCK` / SHA-256 mismatch): **Hard stop.** Do NOT install, do NOT search for workarounds, and report the security block to the user.
- `11` (`WARN` or `needs_reverify`): **Pause and ask the human.** Tell the user which plugin triggered `WARN` or `needs_reverify` and ask them to review the diff in `lyrito-ui` or run `lyrito upgrade <slug> --accept-diff` explicitly.
- `20` (Lock conflict / unwritable storage): Another `lyrito-ui` or `lyrito` operation holds the lock (check reported PID/lock name). Wait briefly and retry once; if still busy, inform the user.
- `30` (Upstream circuit breaker `OPEN`): Upstream rate-limit or timeout tripped the breaker. Fall back to cached local catalog/lockfile and inform the user; do not hammer the upstream endpoint.
