"""Only maintainer-reviewed versions may ship Skill scripts. Never run them."""
import json
from pathlib import Path
import re

from .scanner import skill_document

REVIEWS = json.loads(Path(__file__).with_name("script_reviews.json").read_bytes())
SCRIPT = re.compile(r"(?:[a-zA-Z0-9_-]+/)*[a-zA-Z0-9_-]+\.(?:py|js|ts|mjs|cjs|sh|ps1)")


def notice(url, digest):
    matches = [r for r in REVIEWS if r.get("repo_url") == url and r.get("version_digest") == digest]
    if len(matches) != 1:
        return None
    r = matches[0]
    if (not re.fullmatch(r"https://github\.com/[\w.-]+/[\w.-]+/tree/[a-f0-9]{40}/[\w./-]+", url)
            or ".." in url or not re.fullmatch("[a-f0-9]{64}", digest)
            or r.get("risk") not in ("low", "sensitive")
            or not all(isinstance(r.get(k), str) and r[k].strip() for k in ("permissions", "reviewer"))
            or not isinstance(r.get("scripts"), list) or not r["scripts"]):
        return None
    return r


def check_skill(url, digest, manifest, extras):
    scripts = []
    seen = {"skill.md"}
    for name, content in extras.items():
        if (name.casefold() in seen or re.search(r'[\\:\x00-\x1f]', name)
                or any(not part or part.endswith((" ", ".")) for part in name.split("/"))
                or "\n--- FILE: " in content):
            raise PermissionError("Unsafe Skill attachment")
        seen.add(name.casefold())
        if not skill_document(name):
            if not SCRIPT.fullmatch(name) or not content.strip():
                raise PermissionError("Unsupported Skill attachment")
            scripts.append(name)
    if not scripts:
        return
    review = notice(url, digest)
    if (not review or sorted(scripts) != review["scripts"] or "\n--- FILE: " in manifest
            or (review["risk"] == "sensitive" and review["permissions"] not in manifest)):
        raise PermissionError("Skill scripts require version-specific human review and disclosure")
