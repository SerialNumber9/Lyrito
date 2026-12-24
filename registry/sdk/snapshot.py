"""Download registry data through the local GitHub CLI. Verify before use."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import tempfile

REPO = "repos/SerialNumber9/Lyrito-Registry"
FILES = ("cards.json", "sources.json", "upstream.json", "quarantine.json", "public/feed.json")


def resolve_commit(endpoint, query):
    commit = subprocess.check_output(
        ["gh", "api", "--hostname", "github.com", REPO + endpoint, "--jq", query],
        text=True,
    ).strip()
    if not re.fullmatch("[0-9a-f]{40}", commit):
        raise ValueError("Expected a full commit SHA")
    return commit


def download(output: Path, signed_catalog=False, *, include_cards=True) -> str:
    if output.exists() or output.is_symlink():
        raise FileExistsError(output)
    commit = resolve_commit("/commits/main", ".sha")
    catalog_ref = commit
    if signed_catalog:
        # Only the catalog bytes may come from history. Never roll back policy files.
        catalog_ref = resolve_commit(
            f"/commits?sha={commit}&path=sources.json&per_page=1", ".[0].sha"
        )
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        stage = Path(tmp) / "snapshot"
        (stage / "public").mkdir(parents=True)
        for path in FILES:
            if not include_cards and path == "cards.json":
                continue
            ref = catalog_ref if path == "upstream.json" else commit
            data = subprocess.check_output([
                "gh", "api", "--hostname", "github.com", f"{REPO}/contents/{path}?ref={ref}",
                "-H", "Accept: application/vnd.github.raw+json",
            ])
            (stage / path).write_bytes(data)
        if signed_catalog:
            policy = json.loads(json.loads((stage / "sources.json").read_bytes())["payload"])
            if sha256((stage / "upstream.json").read_bytes()).hexdigest() != policy["sha256"]:
                raise ValueError("Catalog at policy commit does not match current sources.json")
        stage.rename(output)
    return f"Snapshot: {commit}, upstream.json: {catalog_ref}"


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output", type=Path)
    cli.add_argument("--signed-catalog", action="store_true",
                     help="Fetch upstream.json at the latest sources.json change; export still verifies it")
    args = cli.parse_args()
    print(download(args.output, args.signed_catalog))
