# Offhand: notes for coding agents

One Rust exe serves one page to a phone on the local network. Read README.md for what it promises.

| Path | What it does |
| --- | --- |
| `src/main.rs` | options, single instance, start-up |
| `src/http.rs` | the small HTTP server: limits, timeouts, private addresses only |
| `src/api.rs` | routes, the key check, the state JSON |
| `src/timer.rs` | the one pending power action |
| `src/pc.rs` | every Windows call that does something, and the QA stand-in for each |
| `src/pair.rs`, `src/key.rs` | the pairing page and the key |
| `web/` | the page, compiled into the exe |

## Rules

- **It stays small.** No mouse, keyboard, file or command features: a leaked key must stay nearly
  harmless. No async runtime, web framework or front-end build.
- **Everything with a side effect goes through `Pc::act`**, so a `--qa` run only logs it.
- **Power actions always go through `Timer`**, so there is always a moment to cancel.
- **Actions are POST and need the key.** `/pair` keeps its local and Host checks.
- **Nothing runs while idle.** The timer thread wakes only while an action is pending.
- Unsafe code only for system calls, each with a `// SAFETY:` comment.
- Copy: plain, no exclamation marks, no emoji. One accent, amber, for shutting down.

## Releasing

Bump `version` in Cargo.toml, pass QA.md, merge to `main`, then zip `target\release\offhand.exe`,
`scripts\install.ps1`, `scripts\uninstall.ps1` and `LICENSE` as `dist\Offhand-<version>.zip` and run
`gh release create v<version> dist\Offhand-<version>.zip`.
