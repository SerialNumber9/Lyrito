# Lyrito Registry SDK

Search version-specific reviews for AI agent skills, plugins and MCP configurations. The Python SDK verifies the signed catalog, withdrawal feed and quarantine list before returning metadata.

Use Python 3.10+ in a virtual environment. Live requests use an authenticated GitHub CLI.

```sh
python -m pip install lyrito-registry
lyrito-lookup --search github --state ./private/state.json
```

```python
from pathlib import Path
from registry.sdk import search, lookup

state = Path("private/state.json")
rows = search("github", state=state)
print(rows[:3])
# Recheck saved versions on a later refresh.
updated = lookup(rows, state=state)
```

For offline checks, run `lyrito-snapshot ./snapshot --signed-catalog` once online and pass `snapshot=Path("snapshot")` to either function. Refresh the snapshot regularly. Reuse the private checkpoint outside the snapshot.

Lookup matches a commit-pinned `repo_url`, `version_digest` and `format_type` in input order. Clear labels for `None` and treat exceptions as verification failures. Show script permissions when present. Verify the actual files before installation. Static review cannot predict remote server behavior.

[Integration guide](https://github.com/SerialNumber9/Lyrito-Registry/blob/main/Integrations/README.en.md) · [中文指南](https://github.com/SerialNumber9/Lyrito-Registry/blob/main/Integrations/README.md)
