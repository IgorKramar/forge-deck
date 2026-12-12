# Optional integrations

Checked 2026-12-12 against the public sources below. Forge Deck runs independently. These are launch instructions and proposed contracts. No companion repository, agent service or desktop configuration is changed by installing Forge Deck.

## TUI Atlas

[Atlas](https://github.com/IgorKramar/tui-atlas) already has a [Forge Deck 0.3.0 inventory entry](https://github.com/IgorKramar/tui-atlas/blob/06d9bb04eb9c6e8cddf8c568f959bd1b612a816e/data/inventory.json) and a [guide](https://github.com/IgorKramar/tui-atlas/blob/06d9bb04eb9c6e8cddf8c568f959bd1b612a816e/data/guides-c.json). It checks `~/.local/bin/forge-deck` directly. A Cargo installation elsewhere on `PATH` may therefore appear unavailable. Install the verified binary at that path or update the inventory when rebuilding Atlas.

In Atlas, find Forge Deck, refresh availability with `r`, press `Enter`, enter **only arguments** such as `--demo --provider github --lang en`, then confirm with `Enter`. In Forge Deck, try `p` → `Enter` → `Enter` on a run and job. Press `q` outside a dialog to return to Atlas. Demo mode needs no account. Atlas can use an optional `work-run` wrapper found on PATH. Check the launch environment before connecting to a real server.

### Suggested card update for 0.4.0 builds

Atlas compiles its [catalog](https://github.com/IgorKramar/tui-atlas/blob/main/docs/data-contract.md). Verify the installed version before changing its snapshot. Retain the existing inventory ID, set `version` to the verified version and consider `"executable": "forge-deck"` for PATH discovery. Merge the following **fragment** into the matching guide. Extend the existing arrays by key and context. Keep the remaining required fields and refresh source locations and local documentation paths for the reviewed build.

```json
{
  "id": "forge-deck",
  "description": "Репозитории GitHub и GitLab, изменения кода, обсуждения и журналы CI в одном терминале.",
  "launch_args": ["--read-only"],
  "help_args": ["--help"],
  "shortcuts": [
    {"key": "m", "action": "Показать PR или MR проекта", "context": "Репозиторий"},
    {"key": "d", "action": "Посмотреть изменения по файлам", "context": "PR / MR"},
    {"key": "p", "action": "Перейти к запускам CI", "context": "Репозиторий"},
    {"key": "n / N", "action": "Следующее или предыдущее совпадение", "context": "Поиск в журнале"}
  ],
  "examples": [
    {"command": "forge-deck --demo --provider github --lang en", "description": "Попробовать GitHub без сети"},
    {"command": "forge-deck --provider gitlab --read-only", "description": "Открыть GitLab без изменений на сервере"}
  ]
}
```

The proposed read-only default applies to builds that support the flag. Keep the existing empty argument list for 0.3.0. Use the existing English translation when a string already occurs in any of the three catalog maps. Add only missing entries.

```json
{
  "Репозитории GitHub и GitLab, изменения кода, обсуждения и журналы CI в одном терминале.": "GitHub and GitLab repositories, code changes, discussions and CI logs in one terminal.",
  "Показать PR или MR проекта": "List pull or merge requests",
  "Репозиторий": "Repository",
  "Посмотреть изменения по файлам": "Review changes by file",
  "Перейти к запускам CI": "Open CI runs",
  "Следующее или предыдущее совпадение": "Next or previous match",
  "Поиск в журнале": "Log search",
  "Попробовать GitHub без сети": "Try GitHub offline",
  "Открыть GitLab без изменений на сервере": "Browse GitLab without changing server data"
}
```

Before shipping any Atlas update, run its catalog and PTY tests. Check missing binaries, both languages, offline launch, Ctrl+C and terminal restoration. Keep help noninteractive. Never put tokens, shell code or a real private hostname into a catalog example.

## Omarchy

When the binary is on the launcher's PATH, try [omarchy-launch-tui](https://github.com/omacom/omarchy/blob/master/bin/omarchy-launch-tui) with `omarchy-launch-tui forge-deck --demo --provider gitlab`. For a persistent menu entry, [omarchy-tui-install](https://github.com/omacom/omarchy/blob/master/bin/omarchy-tui-install) accepts an app name, command, window style and icon. A suggested configuration is **Forge Deck**, `forge-deck --read-only`, `tile` and a trusted local icon. Check for an existing launcher first. The installer writes a desktop file. Verify the actual terminal size and PATH from the menu. This procedure has not been tested on an Omarchy desktop.

## Codex Chronicle

A future opt-in panel could answer “Which check ran for this change?” using [Chronicle's integration guide](https://github.com/IgorKramar/codex_chronicle/blob/master/docs/INTEGRATION.md), the [public FIP v1 contract](https://github.com/IgorKramar/codex_chronicle/tree/master/contracts/fip/v1) and the [schema](https://github.com/IgorKramar/codex_chronicle/blob/master/contracts/fip/v1/fip.schema.json).

1. Require an explicit local mapping from provider, server, account and repository ID to an authorized Chronicle `project_id`. Use a separate read-only principal. Never forward a forge credential or derive a Chronicle address from repository contents.
2. On demand, check `GET /v1/capabilities` or MCP `get_capabilities`. Use only advertised reads. Always set `project_id`, including for `list_sessions` and `get_recent_activity`. Bound pages and response sizes. Reject mismatched project records.
3. Display session task, status and last activity with a timestamp. Link decisions via `get_decisions` and checks via `get_test_results`. Keep provenance and execution status visible. Only associate a result with a commit if evidence identifies that commit.
4. Label checkpoints and worktrees only when explicitly identified in authorized evidence. A session record does not establish a running process or worktree. Skip unsupported fields. Timeout, missing grants or no mapping must leave ordinary forge navigation usable.

## Kramar Studio Marketplace

The [public conventions](https://github.com/Kramar-IT-Studio/kramar-studio-marketplace/blob/main/README.md#L102-L155) describe product documents and architectural decisions linked through `links_to`. A lightweight integration could show the identifier, title and status of a linked ADR or product specification alongside a change. Resolve only explicitly selected files in the current repository and revision, with size limits. Treat front matter and links as untrusted text. Do not execute plugins, hooks or commands from a repository. No marketplace runtime is needed to read Markdown.
