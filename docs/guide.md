# Forge Deck 0.5 · User guide

[Русский](guide.ru.md) · [Installation](../README.md#install) · [Keys](../README.md#keys) · [Security](../SECURITY.md)

These instructions cover a development build. Install from this checkout with `cargo install --path . --locked` or run `cargo run --locked --bin forge-deck -- --demo --workspace`. No checkout is required to browse remote repositories.

## Start the day

Use `forge-deck --demo --workspace --provider github` to try the workflow offline. For a live session, authenticate the platform CLI, set the exact host and begin with `--read-only`. Press `w` or `:` to find a command or a recent project. Type a substring or shortcut, move with the arrows and press Enter. Esc closes the switcher. Recent projects show their last section and, when available, failures on the last unfiltered first CI page you read. Selecting a project loads its overview. Nothing polls in the background.

- `1` opens repositories, `2` organizations or groups, `3` involved GitHub PRs or the global GitLab MR list. Mark a repository with `*` and open favorites with `F`.
- `4` opens assigned issues. From a repository, `i` opens its issues. Enter shows the description, assignees, labels and milestone. Use `c` for conversation. GitHub lists may include PRs, which the app hides. A filtered page can be empty even if the next page has issues. GitLab searches on the server. GitHub filters the current page.
- `5` reads unread GitHub notifications or pending GitLab to-dos. Enter shows the event, leaving server state unchanged. These feeds have different semantics. Check the original site for full delivery history.
- `h` opens recent commits on the default branch. `t` opens releases. Enter reads a message or notes and asset names. URLs are plain text. No code or asset is executed or downloaded.

## Review a change

Open a repository, press `m`, select a change and press Enter. Check the author, branches, draft status, reviewers and HEAD. A dash or question mark means the server did not supply a value. Start with `--demo` for practice or `--read-only` to inspect real changes without sending anything.

Press `d` for the diff. Use `{` and `}` to jump between files, `K` and `J` for hunks, `/` to search the current page and `n` or `N` to move between matches. Use `[` and `]` for API pages. A missing patch, a warning or an API limit may hide changes. Check the original diff before deciding.

- **Comment on a line.** Focus the main pane. Use `j` and `k` or the arrows to bring the line to the top. The `>` marker selects the source line for `a`. At 110 columns or more, `v` switches to a side-by-side diff. On a replacement, press `|` to switch between the removed and added lines. Check the file and line numbers in the preview. File headings, hunk headers and incomplete patches are unavailable for commenting.
- **Reply in a thread.** Press `u` to read review comments. Scroll the intended discussion to the top and press `a`. GitHub replies go to the root comment. Original positions may refer to an older revision. GitLab shows open or resolved status when supplied. Standalone notes and system events may not accept replies.
- **Leave a general comment.** Open a change or an issue, then press `c` and `a`. General comments do not submit a review.

Return to the change details with Esc. Press `A` to approve where permitted. GitHub also supports `X` to request changes and `C` for a comment-only review. Both require a message. GitLab approval takes no text. Line comments are posted individually. There is no batch submission.

**Merge changes only when authorized.** From change details, `M` starts the merge flow. Check the server, account, repository, change number, source and target branches, HEAD, checks and approvals. GitHub uses a merge commit. GitLab uses the project's merge strategy. Check required policies on the forge itself, particularly when data is missing. Server rules still apply. See the [capability matrix](releases/v0.5.0.md).

## Edit, preview and confirm

Type or paste multiline Markdown. Enter inserts a newline, Tab inserts four spaces, arrows move the cursor and Home or End move within a line. The serialized request must fit in 32 KiB including JSON escaping and position fields. Remove lines starting with `/` on GitLab to avoid quick actions.

`F3` opens a trusted foreground editor for actions that accept text. Set `EDITOR` to one executable such as `nvim` or an absolute path, without flags or shell commands. Save and exit to return. The editor gets a private temporary Markdown file. Its plugins, backups and history remain under your control. Invalid output or a failed editor leaves the original draft intact.

1. Press `F2` to check the destination and preview the action. Scroll with the arrows. The preview shows the plain Markdown source. Esc returns to editing.
2. Press `F4` to recheck and send once. The check must finish before the 60-second preview expires. Enter never confirms. If the branch or revision changed, reload the change and review the new position. Keep the same CLI login throughout the session.
3. Press Esc while editing to close the draft. To remove it locally, use Ctrl+D then `F4` in the discard dialog. Discarding a draft cannot undo a server action.

## Recover a draft or check delivery

In a live session, reopen the same action on the same target under the same account, even after restarting. One draft is stored per provider, host, viewer, object and action type. The project is checked when the draft reopens. Two inline drafts on different lines of one change share a slot. If you select a different line, thread or revision, the saved text stays locked. Return to the original position or preserve the text separately before discarding it. A second session cannot edit the same locked draft.

Drafts contain **unencrypted text** in `$XDG_STATE_HOME/forge-deck/drafts` or `~/.local/state/forge-deck/drafts`. Keep that directory private. A failed save can leave the latest edits only in memory and blocks sending. Demo drafts last only for the process. Using F3 still creates a temporary editor file.

If the response is lost, the operation may have succeeded. Use `F6` in the delivery dialog to look for evidence on the server. If the original change has closed or the action is no longer available, check it directly on the forge. List checks inspect only the first 100 entries at most. A match can belong to an earlier action and an empty result proves nothing. Verify independently on the forge before discarding the local record. Automatic retries stay disabled.

## Inspect CI

`p` opens Actions or pipelines. Filter by exact branch with `/`. Enter twice reaches a log. Scroll with arrows or Page Up/Down, use Left/Right for wide lines and `R` to reload. Finished jobs may be required for GitHub logs. No automatic follow. Verify host, project and run ID before confirming a retry or cancellation. A GitHub job rerun includes dependents. GitLab manual jobs use `S`. Do not retry an uncertain operation until verified on the server.

## Preferences, diagnostics and removal

`T` cycles Tokyo Night, light, terminal and monochrome. `--theme light`, `--theme terminal` and `--theme mono` set a launch preference. NO_COLOR starts monochrome unless explicitly overridden. Language and favorites persist in normal mode. Theme, recent projects and CI summaries last for this process only.

`--doctor --json` reads the first project page. Stdout is one JSON object. Success (exit 0) includes schema 1, version, ok, provider, host, demo and projects_on_first_page. Failure (exit 1) includes schema, version and ok=false. Diagnostics go to stderr. Invalid arguments exit 2. `--demo --doctor` needs no login. A successful check does not imply write permission.

For a 401, check CLI login on this exact server. For 403, check project permissions and rate limits. A 404 may indicate missing permission. For a rate limit wait until the server permits a retry. Refresh manually. Check the CLI and network on timeouts. Never paste debug output or tokens into an issue.

Upgrade by replacing both binaries from a verified archive or reinstalling from source. For Cargo, use `cargo uninstall forge-deck`. For a manual installation remove only the two installed binaries. Keep your preferences unless intentionally resetting them. CLI credentials belong to the provider tools.
