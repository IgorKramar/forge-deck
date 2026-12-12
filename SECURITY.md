# Security and trust boundaries

Report a security concern privately to the maintainer at the address in [Cargo.toml](Cargo.toml). Include a minimal synthetic example, affected version and provider. Never send tokens, production logs, private server names or private repository contents. Do not put sensitive evidence in a public issue.

## Boundaries in the 0.4 development build

| Risk | Control | Residual risk |
| --- | --- | --- |
| Wrong server or account | Validate a hostname and optional port, pass a relative endpoint and explicit hostname to the provider CLI, clear navigation on reconnect. Filter inherited tokens by platform and matching host. | Installed CLIs, their host configuration, account selection, TLS and redirect policies remain trusted. Use a separate OS/CLI profile and XDG config directory per account. Restart after changing login. |
| Untrusted remote output | A VTE parser strips terminal commands before display. Bidirectional override and isolate controls are removed. Markdown, filenames and links are inert. JSON is bounded and CLI diagnostics are mapped to fixed messages. | Private text can still appear in the terminal, screenshots or process memory. Homoglyphs can mislead readers. Search terms appear in request arguments. |
| Child process failure | Explicit arguments, bounded stdout and stderr, one request deadline, cancel flag and process group cleanup. JSON writes use stdin. | Use trusted binaries and a trusted PATH. CLI configuration, helpers and external authentication are outside this process. |
| Wrong action or duplicate write | Use `--read-only` for inspection. Settings and CI prompts identify host, project and target. An uncertain change must be checked on the server. No automatic replay. | The server enforces permissions. A displayed state can change before submission. CI reruns can execute code and incur charges. |
| Comment target and content | Verify the project and object again before preview. Require a separate send key. Block GitLab quick action lines. Keep one draft in memory and lock ambiguous sends. | Account changes outside the app and remote changes during the preview interval may affect posting. A crash loses the draft. Markdown can trigger notifications. |
| Local state | Atomic preference writes, private permissions and a separate migration target. No credential store, persistent repository cache or automatic artifact execution. | Favorites are scoped by forge and host, not account. A read-only session can still save local settings. |
| Release packaging | Explicit asset list, no symlinks, archive membership, mode and build metadata checks, test extracted binaries. | Checksums detect corruption. Verify provenance and use trusted release channels. |

For a custom server, prefer a host-specific login in [gh](https://cli.github.com/manual/gh_help_environment) or [glab](https://docs.gitlab.com/cli/api/). If using environment credentials, bind them explicitly with `GH_HOST` or `GITLAB_HOST`. A CLI token intended for a private server must never be supplied to a process configured for the public default. Do not use global debug logging or disable certificate checks.

Security testing here uses fixtures and isolated subprocesses. No claim of an independent security certification or live enterprise acceptance is made.
