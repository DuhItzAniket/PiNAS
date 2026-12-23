# Contributing to PiNAS

Thanks for helping make Raspberry Pis friendlier! 🥧

## Ways to help
- **Board reports:** run PiNAS (or just `cat /proc/device-tree/model` and `iw list`) on your board and open a *Board report* issue.
- **Recipes:** turn a forum how-to into a safe, reversible recipe ([spec](docs/RECIPES.md)).
- **Code:** pick an issue in the current milestone (see [IMPLEMENTATION_PLAN.md](docs/IMPLEMENTATION_PLAN.md)).
- **Docs & translations:** plain-language guides are as important as code.

## Development setup
```bash
git clone https://github.com/DuhItzAniket/PiNAS.git
cd PiNAS
cargo test --workspace
cargo run -p pinas-cli -- boards
```

## Before opening a PR
```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
For recipe changes, also run `bash -n` and `shellcheck -S warning` on the scripts, and test on real hardware if you can. Say which board/OS in the PR.

## Guidelines
- Follow the [dependency rules](docs/ARCHITECTURE.md#5-crate-map--dependency-rules): only `pinas-core` composes adapters, and `pinas-protocol` stays I/O-free and WASM-compatible.
- Anything that changes a Pi must be a recipe or job with an audit entry. No ad-hoc remote commands from the UI.
- Never log secrets. Pass them through stdin, never on a command line.
- User-facing errors need a plain-language message **and** a suggested fix.
- Significant design changes → add an [ADR](docs/adr/).
- Commit messages: [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:`, `recipe:` …).

## License
By contributing, you agree your contributions are licensed under the [Apache License, Version 2.0](LICENSE), without additional terms.
