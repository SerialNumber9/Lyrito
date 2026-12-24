"""Verify a catalog together with its signed withdrawal and quarantine feeds."""
from contextlib import contextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import tempfile

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

# Trust anchors from Lyrito/src-tauri/src/safety.rs, independent of the input.
FEED_KEY = "44a60496b7bd6742dea4339132361d79c9284b902a626f8d49a70414ecc78493"
QUARANTINE_KEY = "319ff8ef77692ce538e8be45ce78f1328e48b8a0035e6c4b10569cb96eefc362"


def read_feed(path, key, domain):
    envelope = json.loads(path.read_bytes())
    payload = envelope["payload"]
    Ed25519PublicKey.from_public_bytes(bytes.fromhex(key)).verify(
        bytes.fromhex(envelope["signature"]), (domain + "\n" + payload).encode()
    )
    return payload


def checkpoint(payload, previous):
    version = json.loads(payload)["version"]
    if type(version) is not int or version < 1:
        raise ValueError("Invalid policy version")
    current = {"version": version, "hash": sha256(payload.encode()).hexdigest()}
    if previous is not None and (
        type(previous.get("version")) is not int or previous["version"] < 1
        or not re.fullmatch(r"[a-f0-9]{64}", previous.get("hash", ""))
        or (current != previous and version <= previous["version"])
    ):
        raise ValueError("Policy rollback or conflicting version")
    return current


def digests(values):
    if not isinstance(values, list) or any(
        not isinstance(v, str) or not re.fullmatch("[a-f0-9]{64}", v) for v in values
    ):
        raise ValueError("Invalid withdrawal list")
    return set(values)


def verified_tools(root: Path, state: Path):
    from registry import catalog

    sources = json.loads((root / "sources.json").read_bytes())
    tools = catalog.verify({"sources": sources, "catalog": (root / "upstream.json").read_bytes().decode("utf8")})
    # Fail closed if run alongside an older catalog verifier.
    if not callable(getattr(catalog, "check_skill", None)):
        from registry.scanner import skill_document

        for tool in tools:
            if tool["format_type"] == "skill_md" and not all(map(skill_document, tool["extra_files"])):
                raise ValueError("A Skill needs a Lyrito client with script review support")
    feed = read_feed(root / "public/feed.json", FEED_KEY, "lyrito-feed-v1")
    quarantine = read_feed(root / "quarantine.json", QUARANTINE_KEY, "lyrito-quarantine-v1")
    with _state_lock(state):
        blocked = _commit(state, sources["payload"], feed, quarantine)
    return [t for t in tools if t["provenance"]["sha256"] not in blocked]


@contextmanager
def _state_lock(state):
    """Serialize checkpoint changes. OS locks are released even on process exit."""
    state.parent.mkdir(parents=True, exist_ok=True)
    with state.with_name(state.name + ".lock").open("a+b") as handle:
        if os.name == "nt":
            import msvcrt
            handle.seek(0)
            msvcrt.locking(handle.fileno(), msvcrt.LK_LOCK, 1)
        else:
            import fcntl
            fcntl.flock(handle, fcntl.LOCK_EX)
        yield


def _commit(state, sources_payload, feed, quarantine):
    try:
        previous = json.loads(state.read_bytes())
        if not isinstance(previous, dict) or not all(
            isinstance(previous.get(k), dict) for k in ("sources", "feed", "quarantine")
        ):
            raise ValueError("Invalid checkpoint")
    except FileNotFoundError:
        previous = None
    updated = {
        key: checkpoint(payload, previous[key] if previous is not None else None)
        for key, payload in (("sources", sources_payload), ("feed", feed), ("quarantine", quarantine))
    }
    revoked = digests(json.loads(feed)["revoked"])
    if previous is not None:
        revoked |= digests(previous["revoked"])
    updated["revoked"] = sorted(revoked)
    temporary = json.loads(quarantine)["quarantine"]
    if not isinstance(temporary, dict):
        raise ValueError("Invalid quarantine list")
    quarantined = digests(list(temporary))
    if previous is not None and not digests(previous["quarantined"]) <= quarantined:
        raise ValueError("Quarantine list lost a previously blocked digest")
    updated["quarantined"] = sorted(quarantined)
    fh = tempfile.NamedTemporaryFile(dir=state.parent, delete=False)
    tmp = Path(fh.name)
    try:
        with fh:
            fh.write(json.dumps(updated).encode())
        tmp.replace(state)
    finally:
        tmp.unlink(missing_ok=True)
    return revoked | quarantined
