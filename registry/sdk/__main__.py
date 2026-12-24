"""Read verified Lyrito metadata. Without --search, read a JSON array on stdin."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from cryptography.exceptions import InvalidSignature

from . import FORMATS, lookup, search


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--state", type=Path, required=True, help="Persistent private checkpoint")
    cli.add_argument("--snapshot", type=Path, help="Local snapshot instead of GitHub CLI")
    cli.add_argument("--search", help="Search verified names and descriptions")
    cli.add_argument("--format", choices=FORMATS, help="Only with --search")
    args = cli.parse_args()
    if args.format and args.search is None:
        cli.error("--format needs --search")
    try:
        if args.search is None:
            results = lookup(json.load(sys.stdin.buffer), snapshot=args.snapshot, state=args.state)
        else:
            results = search(args.search, state=args.state, snapshot=args.snapshot, kind=args.format)
    except InvalidSignature:
        cli.error("Invalid withdrawal or quarantine signature")
    except subprocess.CalledProcessError:
        cli.error("Snapshot download failed. Check gh auth status and connectivity.")
    except (ValueError, OSError, KeyError, TypeError) as exc:
        cli.error(f"Lookup failed: {exc}")
    print(json.dumps(results))


if __name__ == "__main__":
    main()
