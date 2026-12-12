# Forge Deck 0.4 · User guide

[Русский](guide.ru.md) · [Installation](../README.md#install) · [Keys](../README.md#keys) · [Security](../SECURITY.md)

These instructions cover a development build. Install from this checkout with `cargo install --path . --locked` or run `cargo run --locked --bin forge-deck -- --demo --workspace`. No checkout is required to browse remote repositories.

## Start the day

Use `forge-deck --demo --workspace --provider github` to try the workflow offline. For a live session, authenticate the platform CLI, set the exact host and begin with `--read-only`. Press `w` or `:` to find a command or a recent project. Type a substring or shortcut, move with the arrows and press Enter. Esc closes the switcher. Recent projects show their last section and, when available, failures on the last unfiltered first CI page you read. Selecting a project loads its overview. Nothing polls in the background.

- `1` opens repositories, `2` organizations or groups, `3` involved GitHub PRs or the global GitLab MR list. Mark a repository with `*` and open favorites with `F`.
- `4` opens assigned issues. From a repository, `i` opens its issues. Enter shows the description, assignees, labels and milestone. Use `c` for conversation. GitHub lists may include PRs, which the app hides. A filtered page can be empty even if the next page has issues. GitLab searches on the server. GitHub filters the current page.
- `5` reads unread GitHub notifications or pending GitLab to-dos. Enter shows the event, leaving server state unchanged. These feeds have different semantics. Check the original site for full delivery history.
- `h` opens recent commits on the default branch. `t` opens releases. Enter reads a message or notes and asset names. URLs are plain text. No code or asset is executed or downloaded.

## Review a change

Select a repository, press `m`, then Enter. Verify author, source, target, draft, reviewers and head when returned. A question mark or dash is unknown. A mergeability indication is not authorization. Press `d` for the patch. Use `v` for two columns at 110 or more columns with main focus. Use `{` / `}` for files and `K` / `J` for hunks. Search with `/`, then `n` / `N` on this page. `[` and `]` change API pages. Rust highlighting covers leading keywords and comments. An absent, truncated or malformed patch may prevent a complete review. Check the forge before making a decision.

`u` shows GitHub review comments or GitLab discussions. GitHub may return only the original position. GitLab resolution flags appear only where supplied. Review comments are read-only. `c` opens the general conversation. GitLab notes can include system events. Approvals, inline replies and merge are outside this build.

## Write a general comment

From the conversation opened with `c`, press `a`. Enter creates a newline. Paste Markdown as text. F2 reloads the destination, checks identity, open state and lock flags and shows a plain-text preview. Read the host, project, number and full text. Scroll with the arrows. F4 sends once within 60 seconds. Esc returns to editing. An external CLI account switch is not detected. Do not change accounts mid-session.

One draft stays in process memory. Esc from editing keeps it for this destination. Press `a` there to resume. Ctrl+D then F4 discards it. A draft blocks server switching. It does not survive process loss. Keep a separate copy of long work. The serialized JSON limit is 32 KiB. Lines starting with a slash are rejected on GitLab to avoid quick actions. If delivery is unknown, look up the comment on the server before discarding the draft. The app will not retry it. A successful write refreshes the current page, which may not contain the new comment.

## Inspect CI

`p` opens Actions or pipelines. Filter by exact branch with `/`. Enter twice reaches a log. Scroll with arrows or Page Up/Down, use Left/Right for wide lines and `R` to reload. Finished jobs may be required for GitHub logs. No automatic follow. Verify host, project and run ID before confirming a retry or cancellation. A GitHub job rerun includes dependents. GitLab manual jobs use `S`. Do not retry an uncertain operation until verified on the server.

## Preferences, diagnostics and removal

`T` cycles Tokyo Night, light, terminal and monochrome. `--theme light`, `--theme terminal` and `--theme mono` set a launch preference. NO_COLOR starts monochrome unless explicitly overridden. Language and favorites persist in normal mode. Theme, recent projects and CI summaries last for this process only.

`--doctor --json` reads the first project page. Stdout is one JSON object. Success (exit 0) includes schema 1, version, ok, provider, host, demo and projects_on_first_page. Failure (exit 1) includes schema, version and ok=false. Diagnostics go to stderr. Invalid arguments exit 2. `--demo --doctor` needs no login. A successful check does not imply write permission.

For a 401, check CLI login on this exact server. For 403, check project permissions and rate limits. A 404 may indicate missing permission. For a rate limit wait until the server permits a retry. Refresh manually. Check the CLI and network on timeouts. Never paste debug output or tokens into an issue.

Upgrade by replacing both binaries from a verified archive or reinstalling from source. For Cargo, use `cargo uninstall forge-deck`. For a manual installation remove only the two installed binaries. Keep your preferences unless intentionally resetting them. CLI credentials belong to the provider tools.
