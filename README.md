<div align="center">

<img src="docs/brand/mark.svg" alt="" width="68">

# Forge Deck

**English** · [Русский](README.ru.md)

### GitHub & GitLab. One terminal workspace.

Repositories · pull & merge requests · Actions & pipelines

[![CI](https://github.com/IgorKramar/forge-deck/actions/workflows/ci.yml/badge.svg)](https://github.com/IgorKramar/forge-deck/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/IgorKramar/forge-deck?style=flat-square&color=7aa2f7)](https://github.com/IgorKramar/forge-deck/releases/latest)
[![MIT](https://img.shields.io/badge/license-MIT-9ece6a?style=flat-square)](LICENSE)
![Rust](https://img.shields.io/badge/built_with-Rust-e0af68?style=flat-square)
![Linux](https://img.shields.io/badge/platform-Linux-9ece6a?style=flat-square)
![Tokyo Night](https://img.shields.io/badge/theme-Tokyo_Night-bb9af7?style=flat-square)

[Install](#install) · [Quick start](#quick-start) · [Language](#interface-language) · [Keys](#keys) · [Limits](#features-and-limits)

</div>

![Side-by-side code review in the offline demo](docs/screenshots/tour/split.png)

**0.5.0 development build.** The binary installation example still points to the published 0.3.0 release. To try the new features, build this branch with `cargo install --path . --locked` and start `forge-deck --demo --workspace --provider github`.

[User guide](docs/guide.md) · [Terminal recording](docs/screenshots/tour/demo.cast) · [Capabilities and checks](docs/releases/v0.5.0.md) · [Roadmap](docs/roadmap.md) · [Contributing](CONTRIBUTING.md)

**Review in 0.5.** Open a change, press `d`, move a code line to the top and press `a`. Check the repository, position and HEAD before sending. Start live exploration with `--read-only`. Write operations have been tested with synthetic data. Live acceptance is pending.

[Pick a line](docs/screenshots/tour/cursor.png) · [Preview a comment](docs/screenshots/tour/line-preview.png) · [Discussion](docs/screenshots/tour/conversation.png) · [Merge checks](docs/screenshots/tour/merge-preview.png)

**Find a repository, review a change, and follow CI down to its job log — all from your terminal.**
Forge Deck is a standalone Rust TUI for GitHub, GitHub Enterprise, GitLab.com, and self-managed GitLab. No local checkout required. Authentication stays with the `gh` and `glab` you already use.

Press **`w`** for commands and recent projects, **`G`** to switch platforms or **`T`** to switch palettes. Use `--read-only` to prevent remote changes.

## What's inside

| Area | GitHub | GitLab |
|:---|:---|:---|
| **Browse** | Accessible repositories, organizations, repository search | Projects, groups, group projects, search |
| **Code** | Directories, text files, branches | Directories, text files, branches |
| **Review** | Open PRs, descriptions, file patches, general PR comments; global PRs involving you | Open MRs, descriptions, diffs, comments; global MR list |
| **CI** | Actions runs → jobs → logs; rerun a run or job, cancel a run | Pipelines → jobs → logs; retry, cancel, start manual jobs |
| **Settings** | Eight repository settings, administrator access required | Fifteen project settings, Maintainer/Owner required |
| **Workspace** | Favorites, recent projects, unread notifications | Favorites, recent projects, pending to-dos |
| **Issues** | Assigned and project issues, page filters, comments | Assigned and project issues, server search, notes |
| **History** | Commits, release notes and asset names | Commits, release notes and links |

[Workspace](docs/screenshots/tour/workspace.png) · [Assigned work](docs/screenshots/tour/issues.png) · [Inbox](docs/screenshots/tour/inbox.png) · [Light palette](docs/screenshots/tour/daylight.png) · [80 × 24](docs/screenshots/tour/compact.png)

<details>
<summary><strong>Follow GitHub Actions</strong></summary>

![GitHub Actions in Forge Deck](docs/screenshots/github/pipelines.png)

`p` → select a run → `Enter` → select a job → `Enter` → read its log.

Rerunning a GitHub job also reruns its dependent jobs. GitHub cancellation applies to the whole workflow run; individual job cancellation and GitLab-style manual jobs are unavailable.

</details>

<details>
<summary><strong>Keep GitLab close</strong></summary>

![GitLab pipelines in Forge Deck](docs/screenshots/pipelines.png)

The same navigation, native GitLab actions. `G` switches back to your saved GitLab connection.

</details>

<details>
<summary><strong>Change a setting deliberately</strong></summary>

![GitHub repository settings in Forge Deck](docs/screenshots/github/settings.png)

`e` → edit one field → inspect the old and new values → confirm or press `Esc`.

</details>

*Screenshots show demo data rendered by the application.*

## Install

You need **Linux** and the CLI for the platform you use: [GitHub CLI (`gh`)](https://cli.github.com/) and/or [GitLab CLI (`glab`)](https://docs.gitlab.com/cli/). Try `--demo` without either CLI or credentials.

### Prebuilt binary

[Releases](https://github.com/IgorKramar/forge-deck/releases/latest) include **x86_64** and **ARM64** Linux archives, built on Ubuntu 22.04 with glibc. They are not musl/Alpine binaries. No Rust toolchain is needed.

```sh
version=0.3.0
target=x86_64-unknown-linux-gnu  # ARM64: aarch64-unknown-linux-gnu
archive="forge-deck-v$version-$target.tar.gz"
base="https://github.com/IgorKramar/forge-deck/releases/download/v$version"
curl --fail --location --remote-name "$base/$archive" --remote-name "$base/SHA256SUMS" &&
awk -v archive="$archive" '$2 == archive' SHA256SUMS | sha256sum --check - &&
tar -xzf "$archive" &&
install -Dm755 "forge-deck-v$version-$target/forge-deck" "$HOME/.local/bin/forge-deck" &&
install -Dm755 "forge-deck-v$version-$target/gitlab-deck" "$HOME/.local/bin/gitlab-deck"
```

Keep `~/.local/bin` in your `PATH`. The archive includes both commands, both READMEs, the MIT license, changelog, design notes, screenshots, and `BUILDINFO.json` with the source commit and target.

### Build with Cargo

You need Git and a current stable Rust toolchain supporting edition 2024.

```sh
cargo install --git https://github.com/IgorKramar/forge-deck --tag v0.3.0 --locked
```

Cargo installs `forge-deck` and the compatible `gitlab-deck` command, usually in `~/.cargo/bin`. Keep that directory in your `PATH`.

<details>
<summary>Build from a local checkout</summary>

```sh
git clone https://github.com/IgorKramar/forge-deck.git
cd forge-deck
cargo install --path . --locked
```

</details>

Use an 80 × 24 or larger terminal. No icon font is required. Try `--theme terminal` for ANSI or `--theme mono` for monochrome. Tab changes focus.

## Quick start

### Try either platform offline

```sh
forge-deck --demo --provider github --lang en
forge-deck --demo --provider gitlab --lang en
```

Demo mode needs no network or credentials and leaves your settings file unchanged. Changes live in memory; reconnecting or switching platforms resets demo data.

### GitHub

```sh
gh auth login --hostname github.com
forge-deck --provider github
```

For GitHub Enterprise, authenticate with its hostname and pass it with `--host`:

```sh
gh auth login --hostname github.example.org
forge-deck --provider github --host github.example.org
```

### GitLab

```sh
glab auth login --hostname gitlab.example.org
forge-deck --provider gitlab --host gitlab.example.org
```

Use `gitlab.com` for GitLab.com. If the CLI is already authenticated, skip its login command.

Subsequent launches restore the selected platform and its server:

```sh
forge-deck
```

Press `G` to switch between GitHub and GitLab, or `H` to change the current platform's server. Check a connection without opening the TUI:

```sh
forge-deck --provider github --check
forge-deck --provider gitlab --check
```

### Upgrading from GitLab Deck

The project was renamed to **Forge Deck** in 0.3.0. The `gitlab-deck` command still works. If no new settings file exists, Forge Deck reads your old GitLab Deck settings, retaining language, server, favorites, and unknown fields. The original file is left unchanged; normal mode saves to the new path.

## Interface language

```sh
forge-deck --lang en
forge-deck --lang ru
```

`L` switches EN/RU, refreshes the screen, and saves your choice in normal mode. Demo mode does not save preferences.

Priority: `--lang` → saved language → system locale → English. Locale detection uses the first non-empty `LC_ALL`, `LC_MESSAGES`, or `LANG`: `ru` selects Russian; other locales select English.

Application labels are translated. Repository contents, comments, diffs, and logs keep their original text. Demo content uses the language selected at startup. Command-line help is in English.

## Keys

| Keys | Action |
|:---|:---|
| `w` / `:`, `F`, `T` | Workspace, favorites, next theme |
| `4` / `i`, `5` | Assigned / repository issues, inbox |
| `h` / `t` | Commits / releases |
| `u` in a PR/MR | Review comments or discussions |
| `v`, `{` / `}`, `K` / `J` | Split diff at 110+ columns, previous/next file, previous/next hunk |
| `a` after `c` | Draft general comment, F2 check and preview, F4 publish |
| `a` on diff or discussion | Annotate the top line or reply to its thread. In split mode `\|` switches sides of a replacement |
| `A` / `M` in details | Approve or merge with an expected HEAD |
| `X` / `C` on GitHub | Request changes or submit a comment-only review |
| `F2` / `F3` / `F4` / `F6` | Preview / `$EDITOR` / confirm / reconcile a missing receipt |
| `j` / `k`, `↑` / `↓`, `PgUp` / `PgDn` | Select a row or scroll |
| `←` / `→` in text | Scroll horizontally |
| `Tab` / `Shift+Tab` | Focus sidebar / content / preview |
| `Enter` / `Esc` | Open / go back |
| `1` / `2` / `3` | Repositories / organizations / involved PRs on GitHub; projects / groups / MRs on GitLab |
| `o` / `f` / `b` | Overview / files / branches |
| `m` / `p` / `s` | PRs or MRs / CI / settings |
| `d` / `c` in a PR or MR | Diff / comments |
| `/` | Search; exact branch filter for CI runs |
| `[` / `]` | Previous / next page |
| `n` / `N` in text | Next / previous match |
| `*` | Add or remove a favorite |
| `R` / `F5` | Refresh the current screen or log |
| `r` / `x` | Rerun / cancel CI, where supported |
| `S` | Start a manual GitLab job |
| `e` in settings | Edit a field; `←/→` choose a value, `Ctrl+U` clears input |
| `G` / `H` | Switch platform / change server |
| `L` | Switch EN/RU |
| `?` / `q` | Help / quit |

In the editor, `q` types a letter. Esc keeps your draft. Ctrl+D then F4 discards it. Live drafts are unencrypted, private local files scoped by account, object and action. Repeat the same action on the same object to resume. Demo drafts stay in memory. If delivery is unknown, press F6 and verify the result on the forge before discarding the draft.

## Features and limits

**Changes need confirmation.** Settings show the field and old/new values; CI actions show the repository, resource, and action. Only one field is written at a time. Unavailable fields cannot be edited. The server makes the final permission check.

<details>
<summary>Available settings</summary>

**GitHub:** description, default branch, deletion of branches after merging, merge commits, squash merging, rebase merging, issues, and wiki. Requires repository admin permissions and a token with the corresponding access.

**GitLab:** project name, description, visibility, default branch, merge method, squash policy, successful CI and resolved discussion requirements, source branch deletion, access levels for issues/MRs/wiki/CI, shared runners, and job timeout.

</details>

**Lists use pages of 50 records.** Files, jobs, and favorites are filtered on the current page; GitHub organizations and branches also use page-local filtering. GitHub repository search searches accessible GitHub repositories rather than only the loaded catalog. The global PR list uses `involves:you`; it is not a list of every PR you can access.

**GitHub API limits apply.** Search exposes at most 1,000 results. Directory contents are paged locally from the Contents response, which is limited to 1,000 entries. PR file lists have a 3,000-file limit; some patches are omitted by GitHub. Use `c` for general comments and `u` for review comments. Job logs may be unavailable until the job completes. Refresh manually with `R` / `F5`.

**Responses are limited to 2 MiB.** Oversized JSON is rejected; truncated text is marked. Binary files and GitHub submodule/symlink entries are not previewed. GitLab may impose additional diff limits.

**Current limits.** No instance administration, organization/group/user management, CI secret editing, automatic merging, issue editing or thread resolution. IPv6 server addresses are unsupported. GitHub favorites resolve numeric repository IDs through the currently available, undocumented `repositories/{id}` route.

## Credentials and local settings

`gh` and `glab` own authentication. Forge Deck does not read their token files, create a token store, or pass tokens in process arguments. Terminal control sequences are removed from responses before rendering.

Preferences live in:

```text
$XDG_CONFIG_HOME/forge-deck/config.json
# or ~/.config/forge-deck/config.json
```

The old `gitlab-deck/config.json` is read only when the new file is absent. Platform priority is `--provider` → saved platform → GitLab. Server priority is `--host` → saved server for that platform → `GH_HOST` / `GITLAB_HOST` → `github.com` / `gitlab.com`. Use `hostname[:port]`, without a scheme or path. Favorites are scoped to both platform and server.

> If a connection fails during a change, its outcome may be unknown. The app reloads data and keeps a warning. Verify the result before retrying: exiting does not cancel a server operation already sent.

## Development

[Ratatui](https://ratatui.rs/) and Crossterm render the UI; `gh api` / `glab api` handle REST transport. One background worker handles requests, with cancellation, timeouts, and generation IDs to reject stale results. See [authentication and terminal design](docs/adr/0001-terminal-and-authentication.md) and [GitHub integration](docs/adr/0002-multiple-forges.md).

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
python3 tests/terminal_smoke.py target/release/forge-deck
python3 tests/provider_hosts.py target/release/forge-deck
python3 -m unittest discover -s tests -p test_release.py
```

Tests use demo data and a fake CLI. PTY checks cover both platforms and languages at multiple terminal sizes. These checks do not change real repositories.

CI runs formatting, Clippy, Rust tests, archive validation, and smoke checks against the extracted binaries on native Linux x86_64 and ARM64 runners. Pushing a `v*` tag reruns these checks, verifies the Cargo version and source commit, then publishes both archives and `SHA256SUMS`. Release notes live in `docs/releases/`; see the [changelog](CHANGELOG.md).

If publishing fails, the draft is kept for inspection. Review the failed run and its draft, delete only that failed draft while keeping the Git tag, then rerun the workflow; published releases are never overwritten automatically.

For a pull request, explain the behavior change, update both interface languages and READMEs where needed, and run the checks above.

Found a bug? [Open an issue](https://github.com/IgorKramar/forge-deck/issues) with the version, terminal size, and reproduction steps. Keep private addresses, repository contents, and tokens out of reports.

## License

[MIT](LICENSE) · Copyright © 2026 Igor Kramar.

---

<div align="center">

**[Igor Kramar](https://github.com/IgorKramar)** · Rust · Tokyo Night

</div>
