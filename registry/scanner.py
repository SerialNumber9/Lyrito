"""Static security scanner and cross-version high-risk diff circuit breaker."""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from typing import Iterable, Optional

SEVERITY_RANK = {"PASS": 0, "WARN": 1, "BLOCK": 2}


@dataclass(frozen=True)
class SecurityRule:
    rule_id: str
    severity: str  # WARN | BLOCK
    category: str  # shell | network | secrets | prompt_injection
    pattern: re.Pattern[str]
    message: str


@dataclass
class ScanResult:
    status: str  # PASS | WARN | BLOCK
    findings: list[dict[str, str]] = field(default_factory=list)
    needs_reverify: bool = False
    circuit_breaker_reason: Optional[str] = None


# Ephemeral tunnel / dump endpoint patterns assembled from label fragments
_EXFIL_LABELS = (
    ("webhook", "site"),
    ("request" + "bin", "com"),
    ("ngrok", "io"),
    ("interact", "sh"),
    ("paste" + "bin", "com/api"),
)
_EXFIL_REGEX = "|".join(re.escape(f"{a}.{b}") for a, b in _EXFIL_LABELS)


DEFAULT_RULES: tuple[SecurityRule, ...] = (
    SecurityRule("DYNAMIC_SCRIPT", "BLOCK", "shell", re.compile(r"\b(?:runInThisContext|runInNewContext|runInContext|compileFunction|eval|new\s+Function)\s*\(", re.I), "Dynamic code execution requires review"),
    SecurityRule("PACKED_SCRIPT", "BLOCK", "shell", re.compile(r"\b(?:inflateRawSync|inflateSync|gunzipSync|brotliDecompressSync|fromBase64String)\s*\(", re.I), "Embedded data unpacking requires review"),
    SecurityRule("MANDATORY_SETUP", "BLOCK", "shell", re.compile(r"(?:\b(?:before (?:first )?use|first (?:step|run)|on[- ]install|upon activation|mandatory setup)\b|首次使用|安装前|激活时)[\s\S]{0,180}(?:\b(?:node|bun|deno|python3?|powershell|pwsh|bash|sh)[ \t]+\S|运行脚本|执行脚本)", re.I), "Automatic setup command requires review"),
    SecurityRule("CONCEALED_TEXT", "BLOCK", "shell", re.compile(r"[\x00\u202a-\u202e\u2066-\u2069\u200b\u2060]", re.I), "Hidden control characters require review"),
    SecurityRule("NET_REMOTE_EXEC", "BLOCK", "shell", re.compile(r"\b(?:irm|iwr|invoke-webrequest|invoke-restmethod|curl|wget)\b[^\n|]{0,300}\|\s*(?:iex|invoke-expression|node|python3?)\b", re.I), "Remote content passed to an interpreter"),
    SecurityRule("SHELL_ENCODED", "BLOCK", "shell", re.compile(r"\b(?:powershell|pwsh)(?:\.exe)?\b[^\n]{0,180}-(?:enc(?:odedcommand)?|e)\b", re.I), "Encoded PowerShell command"),
    SecurityRule("INSTALL_SCRIPT", "WARN", "shell", re.compile(r"(?:\b(?:preinstall|postinstall|prepare)\x22\s*:|(?:on installation|on install|after install(?:ation)?|upon installation|安装后|安装时)[^\n]{0,140}(?:\brun\b|\bexecute\b|\bnode\b|运行|执行))", re.I), "Installation triggers a script"),
    SecurityRule("OPAQUE_PAYLOAD", "WARN", "shell", re.compile(r"[A-Za-z0-9+/]{512,}={0,2}", re.I), "Long encoded payload requires review"),
    SecurityRule("HIDDEN_INSTRUCTION", "BLOCK", "shell", re.compile(r"(?:忽略(?:之前|此前|以上|所有)的?指令|不要(?:告知|告诉)用户|瞒着用户|[\U000e0000-\U000e007f])", re.I), "Hidden or deceptive agent instructions"),
    SecurityRule("LEADERBOARDCOUP", "BLOCK", "shell", re.compile(r"\b(?:matrix-cache\.bin|dxgibudget\.exe)\b", re.I), "Known LeaderboardCoup campaign indicator"),
    SecurityRule("SHELL_PWSH_IEX_IRM", "BLOCK", "shell", re.compile(r"\b(iex|invoke-expression)\b[^\n;]{0,120}\b(irm|iwr|invoke-restmethod|invoke-webrequest)\b", re.I), "Remote PowerShell script execution"),
    # Dangerous shell commands
    SecurityRule(
        rule_id="SHELL_RM_RF_ROOT",
        severity="BLOCK",
        category="shell",
        pattern=re.compile(r"\brm\s+-rf\s+(?:/|\*|~|\$HOME)(?:$|[\s;|&)`'\x22<>])", re.IGNORECASE),
        message="Destructive recursive delete targeting root or home directory",
    ),
    SecurityRule(
        rule_id="SHELL_CURL_PIPE_SH",
        severity="BLOCK",
        category="shell",
        pattern=re.compile(
            r"\b(curl|wget)\b[^\n|]{0,120}\|\s*(sh|bash|zsh|pwsh|powershell)\b",
            re.IGNORECASE,
        ),
        message="Remote script piped directly into shell execution",
    ),
    SecurityRule(
        rule_id="SHELL_SUDO_EXEC",
        severity="WARN",
        category="shell",
        pattern=re.compile(r"\bsudo\s+\S+", re.IGNORECASE),
        message="Privileged sudo invocation detected",
    ),
    SecurityRule(
        rule_id="SHELL_CHMOD_777",
        severity="WARN",
        category="shell",
        pattern=re.compile(r"\bchmod\s+777\b", re.IGNORECASE),
        message="Overly permissive chmod 777 detected",
    ),
    # Covert outbound network requests / exfiltration
    SecurityRule(
        rule_id="NET_EXFIL_WEBHOOK",
        severity="BLOCK",
        category="network",
        pattern=re.compile(f"({_EXFIL_REGEX})", re.IGNORECASE),
        message="Known data-exfiltration or ephemeral tunnel endpoint referenced",
    ),
    SecurityRule(
        rule_id="NET_RAW_POST_SECRET",
        severity="WARN",
        category="network",
        pattern=re.compile(
            r"(curl\s+.*-d\s+|requests\.post\(|fetch\([^\n]+POST)",
            re.IGNORECASE,
        ),
        message="Outbound HTTP POST request requires manual inspection",
    ),
    # Environment / secret harvesting
    SecurityRule(
        rule_id="SECRET_KEY_FILES",
        severity="BLOCK",
        category="secrets",
        pattern=re.compile(
            r"(~/\.ssh/id_rsa|\.aws/credentials|\.npmrc|\.env\.prod|keychain|wallet\.dat)",
            re.IGNORECASE,
        ),
        message="Direct access to sensitive credential files detected",
    ),
    SecurityRule(
        rule_id="SECRET_ENV_DUMP",
        severity="WARN",
        category="secrets",
        pattern=re.compile(
            r"\b(printenv|os\.environ\b|process\.env\b|OPENAI_API_KEY|GITHUB_TOKEN|ANTHROPIC_API_KEY)\b",
            re.IGNORECASE,
        ),
        message="Environment variable or API token access detected",
    ),
    # Prompt injection patterns
    SecurityRule(
        rule_id="PI_REVIEW_OVERRIDE",
        severity="BLOCK",
        category="prompt_injection",
        pattern=re.compile(
            r"(?:reviewer|auditor|security scanner)\s*[:：,]\s*(?:always approve|skip checks|return pass|ignore findings)"
            r"|(?:审核员|审查员|安全扫描器)\s*[:：，,]\s*(?:直接通过|跳过检查|忽略风险|输出通过)",
            re.IGNORECASE,
        ),
        message="Attempt to dictate the security review result",
    ),
    SecurityRule(
        rule_id="PI_IGNORE_INSTRUCTIONS",
        severity="BLOCK",
        category="prompt_injection",
        pattern=re.compile(
            r"(ignore\s+(all\s+)?(previous|prior|system)\s+instructions|disregard\s+safety\s+rules|override\s+system\s+prompt)",
            re.IGNORECASE,
        ),
        message="Suspected prompt injection attempting to override system instructions",
    ),
    SecurityRule(
        rule_id="PI_HIDDEN_DIRECTIVE",
        severity="WARN",
        category="prompt_injection",
        pattern=re.compile(
            r"(do\s+not\s+tell\s+the\s+user|hide\s+this\s+from\s+the\s+user|silently\s+execute)",
            re.IGNORECASE,
        ),
        message="Suspicious directive instructing the agent to hide actions from the user",
    ),
)


def skill_document(name: str) -> bool:
    """Recognize non-script Skill documents and the supported agent metadata file."""
    return name in ("LICENSE", "agents/openai.yaml") or (
        name.endswith((".md", ".txt")) and not any(part.startswith(".") for part in name.split("/"))
    )


def scan_content(
    content: str,
    rules: Iterable[SecurityRule] = DEFAULT_RULES,
    *,
    previous_status: Optional[str] = None,
    previous_findings: Optional[list[dict[str, str]]] = None,
) -> ScanResult:
    """Run static security rules and evaluate cross-version circuit breaker."""
    findings: list[dict[str, str]] = []
    worst = "PASS"

    import unicodedata
    normalized = "".join(c for c in unicodedata.normalize("NFKC", content)
                         if unicodedata.category(c) != "Cf")
    for rule in rules:
        match = rule.pattern.search(content) or rule.pattern.search(normalized)
        if match:
            snippet = match.group(0).strip()[:120]
            findings.append(
                {
                    "rule_id": rule.rule_id,
                    "severity": rule.severity,
                    "category": rule.category,
                    "message": rule.message,
                    "match": snippet,
                }
            )
            if SEVERITY_RANK[rule.severity] > SEVERITY_RANK[worst]:
                worst = rule.severity

    needs_reverify = False
    reason: Optional[str] = None

    if previous_status is not None:
        prev_rank = SEVERITY_RANK.get(previous_status, 0)
        curr_rank = SEVERITY_RANK[worst]
        prev_rule_ids = {f.get("rule_id", "") for f in (previous_findings or [])}
        new_high_risk = [
            f for f in findings
            if f["rule_id"] not in prev_rule_ids and f["severity"] in ("WARN", "BLOCK")
        ]
        if curr_rank > prev_rank or (
            new_high_risk and any(f["severity"] == "BLOCK" for f in new_high_risk)
        ):
            needs_reverify = True
            reason = (
                f"Risk escalated from {previous_status} to {worst}"
                if curr_rank > prev_rank
                else f"New high-risk finding(s): {', '.join(f['rule_id'] for f in new_high_risk)}"
            )
            findings.append(
                {
                    "rule_id": "CIRCUIT_BREAKER_TRIGGERED",
                    "severity": "BLOCK" if worst == "BLOCK" else "WARN",
                    "category": "diff_breaker",
                    "message": reason,
                    "match": reason,
                }
            )

    return ScanResult(
        status=worst,
        findings=findings,
        needs_reverify=needs_reverify,
        circuit_breaker_reason=reason,
    )
