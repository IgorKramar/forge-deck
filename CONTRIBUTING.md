# Contributing to Forge Deck

A useful first contribution can be as small as a missing translation, a confusing key hint, or a regression test for a single screen. Search [existing issues](https://github.com/IgorKramar/forge-deck/issues) first. For a larger change, describe the task, provider and expected behavior before committing to a design.

## Run it offline

From a checkout on Linux with stable Rust, run the following command. The demo needs no credentials or provider CLI.

```sh
cargo run --locked --bin forge-deck -- --demo --provider github --lang en
```

Select a repository, press `m`, open a change with `Enter`, then press `d`. Switch platforms with `G` and language with `L`. Try the same path again.

## Find the right test

| If you change… | Start here | Check |
| --- | --- | --- |
| Navigation or request lifetime | `src/app.rs`, `src/model.rs` | Back, refresh and a response arriving after a screen change |
| Layout or text | `src/ui.rs`, `src/i18n.rs` | Both languages at 80 × 24 and a wide size, including keyboard focus |
| API behavior | `src/api.rs`, `src/github.rs`, `src/demo.rs` | Provider-specific fixtures, missing fields, failures and cancellation |
| Startup or preferences | `src/main.rs`, `src/config.rs` | Temporary config directory, both commands and old settings migration |

Use synthetic data and fake CLIs. Keep server names, credentials, repository contents and real logs out of fixtures and screenshots. Treat API responses as untrusted text. Never retry a write whose result is unknown. Use only explicitly authorized disposable repositories for live testing.

## Submit a change

Work on a branch. Add a focused regression test for a bug, update both READMEs for user-visible changes, and keep application labels in English and Russian. Preserve repository text in its original language.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked --bins
python3 tests/terminal_smoke.py target/release/forge-deck
python3 tests/provider_hosts.py target/release/forge-deck
python3 -m unittest discover -s tests -p test_release.py
```

In the pull request, explain what changed for the user, how to try it, which checks ran and what remains unverified. For documentation-only changes, check the affected examples and links. See [CI](.github/workflows/ci.yml) for native builds and archive checks.

Contributions are welcome under the project's [MIT license](LICENSE). Follow the [code of conduct](CODE_OF_CONDUCT.md). Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).
