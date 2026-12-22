"""Local trust policy. Only the desktop updater imports signed bulletins."""
import json
import os
from pathlib import Path
import re

from registry.db import make_slug


def policy():
    root = os.getenv("LYRITO_DATA_DIR") or os.getenv("SKILL_MARKET_HOME")
    path = (Path(root) if root else Path.home() / ".lyrito") / "config/security.json"
    try:
        data = json.loads(path.read_text(encoding="utf8"))
        if not isinstance(data, dict) or set(data) - {
            "publishers", "signatures", "revoked", "require_signed", "feed_version"
        }:
            raise ValueError()
        if not isinstance(data.get("require_signed", False), bool) or not isinstance(data.get("revoked", []), list):
            raise ValueError()
        for field in ["publishers", "signatures"]:
            if not isinstance(data.get(field, {}), dict):
                raise ValueError()
        for digest in data.get("revoked", []):
            if not re.fullmatch("[0-9a-f]{64}", digest):
                raise ValueError()
        return data
    except FileNotFoundError:
        return {}
    except (ValueError, TypeError, OSError) as exc:
        raise PermissionError("Cannot read safety settings") from exc


def authorize(pkg, digests):
    data = policy()
    if set(digests).intersection(data.get("revoked", [])):
        raise PermissionError("Version withdrawn")
    url = pkg.get("repo_url", "")
    if not isinstance(url, str):
        raise PermissionError("Invalid publisher")
    keys = data.get("publishers", {})
    if url in keys:
        try:
            from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
            from cryptography.exceptions import InvalidSignature
        except ImportError as exc:
            raise PermissionError("Publisher verification requires cryptography") from exc
        d = pkg["version_digest"]
        msg = "\n".join(["lyrito-v1", url, pkg["slug"], pkg["format_type"], d])
        try:
            key = Ed25519PublicKey.from_public_bytes(bytes.fromhex(keys[url]))
            key.verify(bytes.fromhex(data["signatures"][d]), msg.encode())
        except (KeyError, TypeError, ValueError, InvalidSignature) as exc:
            raise PermissionError("Publisher verification failed") from exc
    elif data.get("require_signed"):
        raise PermissionError("Unverified publisher")
