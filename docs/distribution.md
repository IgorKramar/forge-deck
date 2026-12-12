# Distribution and platform checks

Checked 2026-12-12. For installation, see the [English](../README.md#install) or [Russian](../README.ru.md#установка) instructions. The public [v0.3.0 release](https://github.com/IgorKramar/forge-deck/releases/tag/v0.3.0) lists two Linux archives and `SHA256SUMS`. Branch builds can include features absent from those archives.

## Local verification without publishing

Use a clean checkout at the intended commit. Run each build on its matching native Linux machine with stable Rust, Python 3 and Git. The repository [CI workflow](../.github/workflows/ci.yml) defines the compiler checks and matrix. From the repository root, after those checks pass, run the following in Bash.

```bash
set -eu
test -z "$(git status --porcelain)"
target=$(rustc -vV | sed -n 's/^host: //p')
case "$target" in
  x86_64-unknown-linux-gnu|aarch64-unknown-linux-gnu) ;;
  *) echo "Use a native Linux glibc release target" >&2; exit 1 ;;
esac
commit=$(git rev-parse HEAD)
cargo build --locked --release --bins --target "$target"
archive=$(python3 scripts/release.py package --target "$target" --commit "$commit")
python3 scripts/release.py check --target "$target" --commit "$commit" --archive "$archive"
sha256sum "$archive"
cargo package --locked --list
cargo package --locked
```

The [archive checker](../scripts/release.py) checks the expected file set and build identity, extracts the binaries and exercises them. A local digest identifies one file. The release checksum step requires both targets and a matching Git tag. A checksum distributed alongside a binary cannot independently establish publisher identity. Keep compiler, OS and library versions with repeatability measurements. A lockfile alone does not establish byte-for-byte reproducibility.

**Pushing a `v*` tag triggers [publication](../.github/workflows/release.yml).** Keep candidate checks local until publication is authorized. Verify the release notes, Cargo version and intended commit before tagging. For an update, save both old executables and a private copy of preferences. Check the new pair with `--version` and `--demo` before replacing them. Restore the pair together if necessary. To uninstall, use `cargo uninstall forge-deck` for a Cargo installation, or remove only the two manually installed executables. Preferences and CLI logins remain separate.

## Package name checks

These are point-in-time public lookups. A missing entry reserves no name. Recheck ownership, aliases and packaging policy before submitting anything.

| Channel | Observation | Next packaging check |
| --- | --- | --- |
| Cargo / crates.io | The [sparse index](https://doc.rust-lang.org/cargo/reference/registry-index.html) returned 404 for `index.crates.io/fo/rg/forge-deck` and `index.crates.io/fo/rg/forge_deck`. The crates.io API returned 403. | Inspect the [package file list and local build](https://doc.rust-lang.org/cargo/reference/publishing.html). Exclude private and generated material. Keep both executable names. |
| Arch User Repository | The [AUR lookup](https://aur.archlinux.org/rpc/v5/info?arg%5B%5D=forge-deck&arg%5B%5D=forge-deck-bin&arg%5B%5D=forge-deck-git) returned zero matches. | Follow [Arch guidelines](https://wiki.archlinux.org/title/AUR_submission_guidelines). Prefer a pinned source tarball with its own digest, a locked Cargo build, an offline demo check and optional provider CLIs. A binary variant would need per-architecture digests and conflicts with the source package. |
| Homebrew | The [Homebrew API](https://formulae.brew.sh/docs/api/) returned 404 for `/api/formula/forge-deck.json` and `/api/cask/forge-deck.json`. Third-party taps were outside the search. | Try a local [formula](https://docs.brew.sh/Formula-Cookbook) with a pinned source checksum, Rust build dependency, both programs and a `--demo --check` test. [Core policy](https://docs.brew.sh/Acceptable-Formulae) requires an upstream stable release. |

## Platform boundaries

| Environment | Evidence and remaining work |
| --- | --- |
| Linux x86_64 and ARM64, glibc | Native release targets. Check each candidate independently on both architectures. Test the extracted archive on the oldest supported glibc before claiming compatibility. |
| WSL, SteamOS, Omarchy | Linux builds are candidates. Verify the actual terminal, CLI discovery in the launch environment, file modes, resize and Ctrl+C. Prefer user-local installation on systems with a read-only OS image. See [launcher notes](integrations.md). |
| Intel and Apple Silicon macOS | Requires native builds, PTY tests and verification of child process groups, cancellation and configuration permissions on each architecture. |
| Native Windows | [Process management](../src/api.rs) and [preference permissions](../src/config.rs) depend on Unix APIs. Design Windows equivalents, including process tree termination and private file ACLs, before testing ConPTY and both CLIs. |

No new package listing or platform support follows from this survey.
