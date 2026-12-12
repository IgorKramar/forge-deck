# Road to 1.0

Working backlog, 2026-12-12. The [public tracker](https://github.com/IgorKramar/forge-deck/issues) had no open issues or pull requests at inspection. Project board access was unavailable. Search again before filing an item. The [0.5 development build](releases/v0.5.0.md) focuses on review actions and recovery. The [0.4 baseline](https://github.com/IgorKramar/forge-deck/tree/7c29e0e) remains available. No live approval, merge or publication is claimed.

| Area | User problem and acceptance | Dependencies and risk | Implemented and evidence | Still open |
| --- | --- | --- | --- | --- |
| M0 · Baseline | Reproduce the existing install and demo before changing behavior. | Same target, locked inputs, isolated preferences | [Comparison](research.md), [baseline and measurements](releases/v0.4.0.md) | Live user feedback |
| M1 · Reliability | A late or duplicate response must leave the new view intact. Reject invalid destinations. | One active generation, trusted CLI | [Request tests](../src/app.rs), [host isolation](../tests/transport_scope.rs) | Per-account preferences, bounded snapshot bytes, TTL, rate headers, documented GitHub favorite lookup |
| M2 · Workspace | Reach recent projects or assigned work with one searchable menu. | Session scope, avoid retaining private responses | [Workspace tests](../tests/demo_flow.rs) | Named groups, saved filters, persistent history by opt-in |
| M3 · Review | Pin the selected line, reply to the intended thread and confirm a decision on the reviewed HEAD. | Provider revision fields, permission signals, CI, branch rules | [Line and side selection](../src/diff.rs), [review requests](../src/review_action.rs), [checks before sending](../src/comment/guard.rs) | Live acceptance, resolving discussions, additional merge strategies, GitHub thread status, large review histories |
| M3 · Recovery | Recover text after restart and prevent duplicate sends when the response is lost. | Private writable state, stable CLI login, trusted editor | [Draft storage](../src/draft_io.rs), [recovery](../src/comment/recovery.rs), [editor instructions](guide.md#edit-preview-and-confirm) | Multiple inline drafts per change, draft browser, broader reconciliation across pages and other write operations |
| M4 · Issues | Read assigned work, comments and pending events without changing state. | GitHub may include PRs, GitLab to-dos differ from notifications | [Issues](../tests/issues.rs), [general comments](../tests/comments.rs), [feeds](../src/feed.rs) | Creation, assignment, labels, milestone changes, closing, boards, mark-read and polling policy |
| M5 · CI | Return to a failing run and inspect the log without fetching every repository. | Manual refresh, no inferred dependencies | [CI snapshots](../src/workspace.rs), [transport](../src/api.rs) | Live multi-project aggregation, log export, follow, real dependency edges and artifact downloads |
| M6 · Terminal | Switch themes and resize without losing the selected diff or leaving raw mode. | Width, fonts and PTY signals | [PTY suite](../tests/terminal_smoke.py), [tour](screenshots/tour/demo.cast) | Mouse, remapping, custom colors, automated signal recovery tests |
| M7 · Distribution | Install either command, diagnose the provider and integrate with launchers. | Native platforms, names and external approvals | [CLI](../tests/cli_language.rs), [distribution](distribution.md), [integrations](integrations.md) | Shell completion, packaging submissions, other operating systems |
| M8 · Acceptance | Verify both archives, live operations and security boundaries. | Disposable projects, trusted release runners, approval | [Threat model](../SECURITY.md), [release tests](../tests/test_release.py) | Native ARM64 acceptance, live provider matrix, signed provenance and launch decision |

## Good first contributions

- Add a fixture for a renamed file with missing patch on a specific server version. Both languages should show the old and new names and an incompleteness warning. Start in `tests/diff.rs`.
- Make the log search match counter distinguish occurrences from matching lines. Test two matches on a Unicode line, next/previous and wraparound in `src/app.rs`.
- Add an optional neutral dark palette. Verify visible selection, matches, warnings and empty states on both providers at 80 × 24. Start in `src/theme.rs`.

## Live acceptance protocol

### Owner setup

1. Designate **two disposable projects**, one per forge. Record their exact hosts, full paths and IDs, test branches and authorized actions. Use test identities for author and reviewer. Include a restricted profile for denial checks. No production code, secrets, deployment hooks or paid runners. Keep project protections enabled.
2. Install [GitHub CLI](https://cli.github.com/) and [GitLab CLI](https://docs.gitlab.com/cli/) where needed. Use separate test profiles for CLI credentials, preferences and drafts. Authenticate each tester interactively with the official [GitHub login](https://cli.github.com/manual/gh_auth_login) and [GitLab login](https://docs.gitlab.com/cli/auth/login/) flows. The commands below assume public hosts. Replace every hostname for a different installation. Do not share tokens, debug traces or credential files.
3. Verify that each doctor command returns exit code 0 and the expected host and provider. Confirm the selected account in the provider CLI. Doctor checks read access to a project page. It does not certify review, CI or merge permissions.

```bash
gh auth login --hostname github.com --web
gh auth status --hostname github.com
forge-deck --provider github --host github.com --doctor --json
forge-deck --provider github --host github.com --read-only

glab auth login --hostname gitlab.com --web
glab auth status --hostname gitlab.com
forge-deck --provider gitlab --host gitlab.com --doctor --json
forge-deck --provider gitlab --host gitlab.com --read-only
```

### Test on disposable projects only

1. Have the author create an assigned issue, an open change with additions, deletions and a rename, and a harmless CI workflow. Use separate changes for blocking and successful reviews. Record server and CLI versions, role and original HEAD. Stop on any host, object or account mismatch.
2. In read-only mode, open the assigned issue with `4` and the change from its repository with `m`, Enter. Compare `d`, `v`, `u` and `c` with the web UI. Verify old and new positions, current revision and CI. Confirm writes are unavailable.
3. Only for approved actions, restart without `--read-only`. Save an inline draft with Esc, restart, return to that line and resume with `a`. Check multiline and Unicode text, then preview with `F2`. Have the author push another commit before `F4`. Expect refusal and retained text. Check that the server received no comment. Reload and verify the new position before starting a fresh draft.
4. Send unique general and line comments, reply to a thread and verify each record independently on the server. Try a comment-only review and request changes on GitHub. Verify approvals with an eligible reviewer. Repeat the relevant checks under restricted permissions. Simulate lost responses only using test doubles. Confirm that `F6` reads without replaying the write.
5. Exercise retry and cancellation only on the authorized harmless workflow. Check a failed job and its log. Verify merge stays blocked on a conflicting change. If explicitly authorized, merge a separate passing change into the disposable target after checking both branches, strategy, HEAD, approvals and checks. Compare the resulting merge state with the forge. Record cleanup and anonymized results.

### Native ARM64 acceptance

Choose either a native Linux ARM64 host or an approved, no-cost ARM64 runner. On a host, check `uname -m` for `aarch64` and the Rust host triple for `aarch64-unknown-linux-gnu`. Use a clean checkout of the exact candidate commit. Run the tests in [CI](../.github/workflows/ci.yml) and the [archive build and verification procedure](distribution.md#local-verification-without-publishing) on that machine.

For GitHub Actions, the maintainer can [run the CI workflow manually](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow) on the candidate branch. Confirm the run points to the intended commit. Inspect both native jobs and the extracted-binary checks. Download both artifacts, verify their build metadata and record checksums with the workflow URL. A branch push alone does not run this matrix. Do not push a release tag during testing.
