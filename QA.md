# QA

A release passes all of these:

1. `cargo clippy --all-targets -- -D warnings`
2. `cargo test`, and on a PC with sound `cargo test -- --ignored`
3. `qa\qa.ps1`: exit 0. It starts the release exe with `--qa` and checks start-up (S), the page (W),
   the key and pairing (K), sound, media and lock (A), power, cancel and timers (P), bad connections
   (R), and CPU, memory and size (F). CI runs it too.
4. The page at 375 x 812: no sideways scroll, the three power choices, the countdown and Cancel, the
   slider, an unpaired phone, and a PC that does not answer.

A QA run never touches the PC: it listens on 127.0.0.1, and writes actions to
`%TEMP%\offhand-qa-<port>\actions.log` instead of doing them.
