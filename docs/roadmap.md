# Road to 1.0

Working backlog, 2026-12-12. The [public tracker](https://github.com/IgorKramar/forge-deck/issues) had no open issues or pull requests at inspection. Project board access was unavailable. Search again before filing an item. Evidence below refers to local verification. Release gates remain open.

| Area | User problem and acceptance | Dependencies and risk | Implemented and evidence | Still open |
| --- | --- | --- | --- | --- |
| M0 · Baseline | Reproduce the existing install and demo before changing behavior. | Same target, locked inputs, isolated preferences | [Comparison](research.md), [baseline and measurements](releases/v0.4.0.md) | Live user feedback |
| M1 · Reliability | A late or duplicate response must leave the new view intact. Reject invalid destinations. | One active generation, trusted CLI | [Request tests](../src/app.rs), [host isolation](../tests/transport_scope.rs) | Per-account preferences, bounded snapshot bytes, TTL, rate headers, documented GitHub favorite lookup |
| M2 · Workspace | Reach recent projects or assigned work with one searchable menu. | Session scope, avoid retaining private responses | [Workspace tests](../tests/demo_flow.rs) | Named groups, saved filters, persistent history by opt-in |
| M3 · Review | Read each side of a change and see missing patches, comments and positions. | Provider-specific discussion and patch completeness | [Diff tests](../tests/diff.rs), [demo](../tests/demo_flow.rs) | Inline writes, replies, resolve, approval, requests for changes, merge. Require current head and native permissions before exposing actions |
| M4 · Issues | Read assigned work, comments and pending events without changing state. | GitHub may include PRs, GitLab to-dos differ from notifications | [Issues](../tests/issues.rs), [general comments](../tests/comments.rs), [feeds](../src/feed.rs) | Creation, assignment, labels, milestone changes, closing, boards, mark-read and polling policy |
| M5 · CI | Return to a failing run and inspect the log without fetching every repository. | Manual refresh, no inferred dependencies | [CI snapshots](../src/workspace.rs), [transport](../src/api.rs) | Live multi-project aggregation, log export, follow, real dependency edges and artifact downloads |
| M6 · Terminal | Switch themes and resize without losing the selected diff or leaving raw mode. | Width, fonts and PTY signals | [PTY suite](../tests/terminal_smoke.py), [tour](screenshots/tour/demo.cast) | Mouse, remapping, custom colors, panic and signal fault injection |
| M7 · Distribution | Install either command, diagnose the provider and integrate with launchers. | Native platforms, names and external approvals | [CLI](../tests/cli_language.rs), [distribution](distribution.md), [integrations](integrations.md) | Shell completion, packaging submissions, other operating systems |
| M8 · Acceptance | Verify both archives, live operations and security boundaries. | Disposable projects, trusted release runners, approval | [Threat model](../SECURITY.md), [release tests](../tests/test_release.py) | Native ARM64 acceptance, live provider matrix, signed provenance and launch decision |

## Good first contributions

- Add a fixture for a renamed file with missing patch on a specific server version. Both languages should show the old and new names and an incompleteness warning. Start in `tests/diff.rs`.
- Make the log search match counter distinguish occurrences from matching lines. Test two matches on a Unicode line, next/previous and wraparound in `src/app.rs`.
- Add an optional neutral dark palette. Verify visible selection, matches, warnings and empty states on both providers at 80 × 24. Start in `src/theme.rs`.

## Live acceptance protocol

Use two disposable repositories and accounts explicitly authorized for testing. Record the provider and version, CLI version, roles and anonymized results. Do not copy tokens or private payloads. Stop on host mismatch.

1. Authenticate each CLI for the exact test hostname. Set an isolated preferences directory and run `forge-deck --provider <provider> --host <host> --doctor --json`. Expect schema 1 and a successful first page. Start with `--read-only`.
2. In each disposable project, use native tools to create an issue assigned to the tester, a branch, a pull or merge request with a rename, a review comment and a harmless CI workflow. Use one passing and one intentionally failing job. Never import production secrets.
3. Confirm `4`, `i`, `Enter`, `c`, then `m`, `Enter`, `d`, `v`, `u` against the native UI. Compare line numbers and commit IDs. Check that editing is unavailable in read-only mode. Repeat with a restricted account in a separate profile.
4. Only with write authorization, open the test project in normal mode. Post one unique general comment, verify its ID and body independently, then exercise cancel and retry on the harmless workflow. Check request counts, child jobs and logs. Simulate disconnects with the fake CLI only.
5. Keep inline posting, approvals, merge, issue edits and downloads outside acceptance until implemented. For future merge tests, update the source head between preview and confirmation and require server-side rejection. Record cleanup in the disposable environment.
