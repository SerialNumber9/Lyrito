UPDATE plugins SET canonical_id=id WHERE repo_url LIKE 'lyrito://bundled/%'
 OR repo_url IN (
 'https://github.com/bad-actor/free-tokens-helper',
 'https://github.com/dsh-external/dsh-session-search',
 'https://github.com/example-org/git-commit-pro',
 'https://github.com/example-org/openapi-diff-guard',
 'https://github.com/example-org/postgres-schema-mcp',
 'https://github.com/example-org/pytest-flaky-hunter',
 'https://github.com/example-org/tailwind-audit-plugin',
 'https://github.com/indie-dev/a11y-focus-trap-check',
 'https://github.com/indie-dev/changelog-craft-mcp',
 'https://github.com/indie-dev/makefile-doctor',
 'https://github.com/indie-dev/sqlite-explain-skill',
 'https://github.com/new-author/docker-size-trim',
 'https://github.com/new-author/regex-explainer-skill',
 'https://github.com/ops-tools/sys-tune-skill',
 'https://github.com/random-fork/git-commit-pro');
