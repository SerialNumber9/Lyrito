"""Local AI Agent detection and one-click plugin/MCP/DSH-bundle installation."""

from __future__ import annotations

import hashlib
import json
from registry.scanner import scan_content, skill_document
from registry.script_review import check_skill
import os
import pathlib
import re
import shutil
from dataclasses import dataclass
from typing import Any, Optional

_GH_REPO_RE = re.compile(r"github\.com[:/]([^/]+/[^/.]+?)(?:\.git)?/?$", re.IGNORECASE)


@dataclass(frozen=True)
class AgentSpec:
    id: str
    name: str
    binaries: tuple[str, ...]
    config_rel: str
    skills_rel: str
    mcp_config_rel: Optional[str]
    supported_formats: tuple[str, ...]
    project_skills_rel: str
    home_env_var: Optional[str] = None
    dsh_default_profile: Optional[str] = None


AGENT_SPECS: tuple[AgentSpec, ...] = (
    AgentSpec(
        id="deepseek_harness",
        name="DeepSeek Harness (DSH)",
        binaries=("dsh",),
        config_rel=".dsh",
        skills_rel=".dsh/skills",
        mcp_config_rel=None,
        supported_formats=("dsh_bundle", "skill_md"),
        project_skills_rel=".dsh/skills",
        home_env_var="DSH_HOME",
        dsh_default_profile="web",
    ),
    AgentSpec(
        id="claude_code",
        name="Claude Code",
        binaries=("claude",),
        config_rel=".claude",
        skills_rel=".claude/skills",
        mcp_config_rel=".claude.json",
        supported_formats=("skill_md", "mcp_json", "agent_plugin_v1"),
        project_skills_rel=".claude/skills",
    ),
    AgentSpec(
        id="cursor",
        name="Cursor",
        binaries=("cursor",),
        config_rel=".cursor",
        skills_rel=".cursor/skills",
        mcp_config_rel=".cursor/mcp.json",
        supported_formats=("skill_md", "mcp_json", "agent_plugin_v1"),
        project_skills_rel=".cursor/skills",
    ),
    AgentSpec(
        id="codex",
        name="OpenAI Codex CLI",
        binaries=("codex",),
        config_rel=".codex",
        skills_rel=".codex/skills",
        mcp_config_rel=".codex/mcp.json",
        supported_formats=("skill_md", "mcp_json", "agent_plugin_v1"),
        project_skills_rel=".codex/skills",
    ),
    AgentSpec(
        id="gemini_cli",
        name="Gemini CLI",
        binaries=("gemini",),
        config_rel=".gemini",
        skills_rel=".gemini/skills",
        mcp_config_rel=".gemini/settings.json",
        supported_formats=("skill_md", "mcp_json", "agent_plugin_v1"),
        project_skills_rel=".gemini/skills",
    ),
    AgentSpec(
        id="github_copilot",
        name="GitHub Copilot",
        binaries=("gh",),
        config_rel=".copilot",
        skills_rel=".copilot/skills",
        mcp_config_rel=".vscode/mcp.json",
        supported_formats=("skill_md", "mcp_json"),
        project_skills_rel=".github/skills",
    ),
    AgentSpec(
        id="windsurf",
        name="Windsurf",
        binaries=("windsurf",),
        config_rel=".codeium/windsurf",
        skills_rel=".codeium/windsurf/skills",
        mcp_config_rel=".codeium/windsurf/mcp_config.json",
        supported_formats=("skill_md", "mcp_json"),
        project_skills_rel=".windsurf/skills",
    ),
    AgentSpec(
        id="antigravity",
        name="Antigravity",
        binaries=("antigravity", "agy"),
        config_rel=".gemini/config",
        skills_rel=".gemini/config/skills",
        mcp_config_rel=".gemini/config/mcp_config.json",
        supported_formats=("skill_md", "mcp_json"),
        project_skills_rel=".agents/skills",
    ),
    AgentSpec(
        id="grok_build",
        name="Grok Build",
        binaries=("grok",),
        config_rel=".grok",
        skills_rel=".grok/skills",
        mcp_config_rel=None,
        supported_formats=("skill_md",),
        project_skills_rel=".grok/skills",
        home_env_var="GROK_HOME",
    ),
    AgentSpec(
        id="qoder_cn",
        name="Qoder CN",
        binaries=("qoder-cn",),
        config_rel=".qoder-cn",
        skills_rel=".qoder-cn/skills",
        mcp_config_rel=".qoder-cn/settings.json",
        supported_formats=("skill_md", "mcp_json"),
        project_skills_rel=".agents/skills",
        home_env_var=None,
    ),
    AgentSpec(
        id="devin_desktop",
        name="Devin Desktop",
        binaries=("devin",),
        config_rel=".config/devin",
        skills_rel=".config/devin/skills",
        mcp_config_rel=None,
        supported_formats=("skill_md",),
        project_skills_rel=".agents/skills",
        home_env_var=None,
    ),
    AgentSpec(
        id="opencode",
        name="OpenCode",
        binaries=("opencode",),
        config_rel=".config/opencode",
        skills_rel=".config/opencode/skills",
        mcp_config_rel=None,
        supported_formats=("skill_md",),
        project_skills_rel=".opencode/skills",
        home_env_var=None,
    ),
    AgentSpec(
        id="hermes",
        name="Hermes",
        binaries=("hermes",),
        config_rel=".hermes",
        skills_rel=".hermes/skills",
        mcp_config_rel=None,
        supported_formats=("skill_md",),
        project_skills_rel=".hermes/skills",
        home_env_var="HERMES_HOME",
    ),
    AgentSpec(
        id="kiro",
        name="Kiro",
        binaries=("kiro", "kiro-cli"),
        config_rel=".kiro",
        skills_rel=".kiro/skills",
        mcp_config_rel=".kiro/settings/mcp.json",
        supported_formats=("skill_md", "mcp_json"),
        project_skills_rel=".kiro/skills",
        home_env_var=None,
    ),
    AgentSpec(
        id="oh_my_pi",
        name="Oh My Pi",
        binaries=("omp",),
        config_rel=".omp/agent",
        skills_rel=".omp/agent/skills",
        mcp_config_rel=".omp/agent/mcp.json",
        supported_formats=("skill_md", "mcp_json"),
        project_skills_rel=".omp/skills",
        home_env_var=None,
    ),
)

_SPEC_BY_ID = {spec.id: spec for spec in AGENT_SPECS}


def _resolve_agent_root(spec: AgentSpec, home: pathlib.Path) -> pathlib.Path:
    if spec.home_env_var:
        env_val = os.environ.get(spec.home_env_var, "").strip()
        if env_val:
            return pathlib.Path(env_val)
    return home / spec.config_rel


def _resolve_skills_dir(spec: AgentSpec, home: pathlib.Path) -> pathlib.Path:
    if spec.home_env_var and os.environ.get(spec.home_env_var, "").strip():
        return _resolve_agent_root(spec, home) / "skills"
    return home / spec.skills_rel


def detect_local_agents(
    *,
    home_dir: Optional[pathlib.Path] = None,
    only_detected: bool = False,
) -> list[dict[str, Any]]:
    """Probe PATH binaries and user config directories to detect installed AI agents."""
    home = home_dir or pathlib.Path.home()
    results: list[dict[str, Any]] = []

    for spec in AGENT_SPECS:
        binary_path: Optional[str] = None
        for cmd in spec.binaries:
            found = shutil.which(cmd)
            if found:
                binary_path = found
                break

        config_dir = _resolve_agent_root(spec, home)
        skills_dir = _resolve_skills_dir(spec, home)
        mcp_path = (home / spec.mcp_config_rel) if spec.mcp_config_rel else None

        config_exists = config_dir.exists()
        mcp_exists = bool(mcp_path and mcp_path.exists())
        antigravity_data = spec.id == "antigravity" and any(
            (home / rel).is_dir()
            for rel in (".gemini/antigravity", ".gemini/antigravity-cli", ".antigravity")
        )
        detected = bool(binary_path or config_exists or mcp_exists or antigravity_data)

        if only_detected and not detected:
            continue

        entry: dict[str, Any] = {
            "id": spec.id,
            "name": spec.name,
            "detected": detected,
            "binary_path": binary_path,
            "config_dir": str(config_dir),
            "config_exists": config_exists,
            "skills_dir": str(skills_dir),
            "mcp_config_path": str(mcp_path) if mcp_path else None,
            "mcp_config_exists": mcp_exists,
            "supported_formats": list(spec.supported_formats),
        }
        if spec.dsh_default_profile:
            profiles_dir = config_dir / "profiles"
            found_profiles = (
                sorted(p.name for p in profiles_dir.iterdir() if p.is_dir())
                if profiles_dir.exists()
                else []
            )
            entry["profiles"] = found_profiles or [spec.dsh_default_profile]
        results.append(entry)

    return results


def _merge_mcp_servers(mcp_path: pathlib.Path, incoming_raw: str) -> list[str]:
    """Safely merge incoming mcp.json server entries into an agent's MCP config file."""
    incoming_obj = json.loads(incoming_raw)
    incoming_servers = incoming_obj.get("mcpServers", incoming_obj.get("servers", {}))
    if not isinstance(incoming_servers, dict) or not incoming_servers:
        return []

    existing: dict[str, Any] = {}
    if mcp_path.exists():
        raw = mcp_path.read_text(encoding="utf-8").strip()
        if raw:
            try:
                existing = json.loads(raw)
            except json.JSONDecodeError as exc:
                raise ValueError(f"Existing MCP config is not valid JSON: {mcp_path} ({exc})") from exc
    target_servers = existing.setdefault("mcpServers", {})
    merged_keys: list[str] = []
    for key, cfg in incoming_servers.items():
        if key in target_servers and target_servers[key] != cfg:
            raise PermissionError("MCP_CONFIG_CONFLICT")
        target_servers[key] = cfg
        merged_keys.append(key)

    if mcp_path.exists():
        backup_path = mcp_path.with_suffix(mcp_path.suffix + ".bak")
        backup_path.write_text(mcp_path.read_text(encoding="utf-8"), encoding="utf-8")

    mcp_path.parent.mkdir(parents=True, exist_ok=True)
    mcp_path.write_text(json.dumps(existing, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return merged_keys


def _register_dsh_profile_bundle(
    dsh_home: pathlib.Path,
    *,
    profile: str,
    package_name: str,
    bundle_dir: pathlib.Path,
) -> pathlib.Path:
    """Register an installed DSH bundle in <DSH_HOME>/profiles/<profile>/package.json."""
    profile_dir = dsh_home / "profiles" / profile
    profile_dir.mkdir(parents=True, exist_ok=True)
    pkg_json_path = profile_dir / "package.json"

    existing: dict[str, Any] = {}
    if pkg_json_path.exists():
        raw = pkg_json_path.read_text(encoding="utf-8").strip()
        if raw:
            try:
                existing = json.loads(raw)
            except json.JSONDecodeError as exc:
                raise ValueError(f"Existing DSH profile package.json is invalid JSON: {pkg_json_path} ({exc})") from exc
        backup_path = pkg_json_path.with_suffix(".json.bak")
        backup_path.write_text(pkg_json_path.read_text(encoding="utf-8"), encoding="utf-8")

    existing.setdefault("name", f"dsh-profile-{profile}")
    existing.setdefault("private", True)
    deps = existing.setdefault("dependencies", {})
    deps[package_name] = f"link:{bundle_dir.as_posix()}"

    dsh_cfg = existing.setdefault("dsh", {})
    profile_cfg = dsh_cfg.setdefault("profile", {})
    bundles = profile_cfg.setdefault("bundles", ["@deepseek-ai/dsh-base"])
    if package_name not in bundles:
        bundles.append(package_name)

    pkg_json_path.write_text(json.dumps(existing, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return pkg_json_path


def _build_dsh_cli_command(pkg: dict[str, Any], profile: str, bundle_dir: pathlib.Path) -> str:
    repo_url = pkg.get("repo_url") or ""
    m = _GH_REPO_RE.search(repo_url)
    if m:
        return f'dsh plugin --profile {profile} add "github:{m.group(1)}#main"'
    return f'dsh plugin --profile {profile} add "link:{bundle_dir.as_posix()}"'


def audit_package(pkg, *, expected_slug=None, expected_digest=None):
    from registry.safety import authorize
    digests = audit_contents(pkg, expected_slug=expected_slug, expected_digest=expected_digest)
    authorize(pkg, digests)


def audit_contents(pkg, *, expected_slug=None, expected_digest=None):
    """Recheck the actual response, including every file, before any write."""
    if not isinstance(pkg, dict) or pkg.get("security_status") != "PASS" or pkg.get("needs_reverify") is not False:
        raise PermissionError("Package is blocked or requires review")
    slug = pkg.get("slug")
    if not isinstance(slug, str) or not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9._-]*", slug) or slug.endswith("."):
        raise ValueError("Invalid package slug")
    if expected_slug is not None and slug != expected_slug:
        raise PermissionError("Unexpected package")
    files = pkg.get("files")
    main = {"skill_md":"SKILL.md", "agent_plugin_v1":"plugin.json", "mcp_json":"mcp.json",
            "dsh_bundle":"package.json"}.get(pkg.get("format_type"))
    if not main or not isinstance(files, dict) or main not in files:
        raise ValueError("Missing package manifest")
    from .mcp import validate
    validate(pkg)
    seen = set()
    for name, content in files.items():
        if (not isinstance(name, str) or not isinstance(content, str) or "\n--- FILE: " in content or name.casefold() in seen
                or any(not part or part.endswith((" ", ".")) or re.fullmatch(r"(?i)(con|aux|prn|nul|com[1-9]|lpt[1-9])(\..*)?", part)
                       for part in name.split("/")) or re.search(r'[\\:\x00-\x1f]', name)):
            raise ValueError("Unsafe package file")
        seen.add(name.casefold())
        if scan_content(content).status != "PASS":
            raise PermissionError("Local security scan rejected package")
    # Older Python catalogs inserted a second newline before each file.
    digests = set()
    # Script approvals bind exact bytes, including trailing newlines.
    has_scripts = main == "SKILL.md" and any(not skill_document(n) for n in files if n != main)
    for sep in (("\n",) if has_scripts else ("\n", "\n\n")):
        combined = files[main] + "".join(f"{sep}--- FILE: {n} ---\n{files[n]}" for n in sorted(files) if n != main)
        digests.add(hashlib.sha256(combined.encode()).hexdigest())
    digest = pkg.get("version_digest")
    if not isinstance(digest, str) or digest not in digests or (expected_digest is not None and expected_digest != digest):
        raise PermissionError("Package digest mismatch")
    if main == "SKILL.md":
        check_skill(pkg.get("repo_url"), digest, files[main], {k: v for k, v in files.items() if k != main})
    return digests


def check_install_paths(target, files):
    for name in files:
        path = target / name
        for part in (path, *path.parents):
            if part.is_symlink() or getattr(part, "is_junction", lambda: False)():
                raise PermissionError("Install path contains a link")
        if path.exists() and (not path.is_file() or path.stat().st_nlink > 1):
            raise PermissionError("Unsafe install destination")


def install_package_for_agent(
    pkg: dict[str, Any],
    agent_id: str,
    *,
    home_dir: Optional[pathlib.Path] = None,
    scope: str = "user",
    project_dir: Optional[pathlib.Path] = None,
    dsh_profile: str = "web",
    allow_blocked: bool = False,
) -> dict[str, Any]:
    """Install a resolved plugin package directly into the target local AI agent."""
    spec = _SPEC_BY_ID.get(agent_id)
    if not spec:
        raise ValueError(f"Unknown agent_id: {agent_id}. Valid options: {sorted(_SPEC_BY_ID)}")

    audit_package(pkg)
    if scope not in ("user", "project") or not re.fullmatch(r"[a-zA-Z0-9_-]+", dsh_profile):
        raise ValueError("Invalid scope or profile")

    fmt = pkg.get("format_type", "skill_md")
    if fmt not in spec.supported_formats:
        raise ValueError(f"Agent '{spec.name}' does not support format '{fmt}'.")

    home = home_dir or pathlib.Path.home()
    slug = pkg["slug"]

    # DeepSeek Harness bundle installation (<DSH_HOME>/plugins/<slug> + profile registration)
    if spec.id == "deepseek_harness" and fmt == "dsh_bundle":
        dsh_home = _resolve_agent_root(spec, home)
        if scope == "project":
            target_dir = (project_dir or pathlib.Path.cwd()) / ".dsh" / "plugins" / slug
        else:
            target_dir = dsh_home / "plugins" / slug
        check_install_paths(target_dir, pkg["files"])
        target_dir.mkdir(parents=True, exist_ok=True)

        written_files: list[str] = []
        for rel_name, content in (pkg.get("files") or {}).items():
            safe_rel = pathlib.Path(rel_name)
            if safe_rel.is_absolute() or ".." in safe_rel.parts:
                raise ValueError(f"Unsafe file path in bundle: {rel_name}")
            out_path = target_dir / safe_rel
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_bytes(content.encode())
            written_files.append(str(out_path))

        pkg_name = slug
        pkg_json_raw = (pkg.get("files") or {}).get("package.json")
        if pkg_json_raw:
            try:
                parsed_pkg = json.loads(pkg_json_raw)
                pkg_name = parsed_pkg.get("name") or slug
            except json.JSONDecodeError:
                pass

        profile_name = dsh_profile or spec.dsh_default_profile or "web"
        profile_pkg_path = _register_dsh_profile_bundle(
            dsh_home,
            profile=profile_name,
            package_name=pkg_name,
            bundle_dir=target_dir,
        )
        return {
            "agent_id": spec.id,
            "agent_name": spec.name,
            "slug": slug,
            "package_name": pkg_name,
            "version_digest": pkg.get("version_digest"),
            "security_status": pkg.get("security_status"),
            "scope": scope,
            "installed_dir": str(target_dir),
            "written_files": written_files,
            "merged_mcp_config": None,
            "merged_mcp_servers": [],
            "dsh_profile": profile_name,
            "dsh_profile_manifest": str(profile_pkg_path),
            "dsh_cli_command": _build_dsh_cli_command(pkg, profile_name, target_dir),
        }

    # Standard skill_md / mcp_json / agent_plugin_v1 installation
    if scope == "project":
        base_dir = (project_dir or pathlib.Path.cwd()) / spec.project_skills_rel
    else:
        base_dir = _resolve_skills_dir(spec, home)

    target_dir = base_dir / slug
    check_install_paths(target_dir, pkg["files"])
    merged_mcp_servers: list[str] = []
    merged_mcp_config: Optional[str] = None
    if fmt in ("agent_plugin_v1","mcp_json") and scope == "user" and spec.mcp_config_rel:
        mcp_content = (pkg.get("files") or {}).get("mcp.json")
        if mcp_content:
            mcp_path = home / spec.mcp_config_rel
            merged_mcp_servers = _merge_mcp_servers(mcp_path, mcp_content)
            if merged_mcp_servers:
                merged_mcp_config = str(mcp_path)

    target_dir.mkdir(parents=True, exist_ok=True)

    written_files = []
    for filename, content in (pkg.get("files") or {}).items():
        safe_rel = pathlib.Path(filename)
        if safe_rel.is_absolute() or ".." in safe_rel.parts:
            raise ValueError(f"Unsafe file path in package: {filename}")
        out_path = target_dir / safe_rel
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_bytes(content.encode())
        written_files.append(str(out_path))

    return {
        "agent_id": spec.id,
        "agent_name": spec.name,
        "slug": slug,
        "version_digest": pkg.get("version_digest"),
        "security_status": pkg.get("security_status"),
        "scope": scope,
        "installed_dir": str(target_dir),
        "written_files": written_files,
        "merged_mcp_config": merged_mcp_config,
        "merged_mcp_servers": merged_mcp_servers,
    }
