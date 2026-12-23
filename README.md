<div align="center">

<img src="web/icon.png" width="88" alt="Offhand">

# Offhand

**Turn your Windows PC off from your phone.**<br>
One small Rust program on the PC, one page or a 25 KB Android app on the phone. No ads, no account.

[![Release](https://img.shields.io/github/v/release/AGregDev/offhand?style=flat-square&color=f0a24b&labelColor=1c1a18)](https://github.com/AGregDev/offhand/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/AGregDev/offhand/ci.yml?style=flat-square&label=CI&labelColor=1c1a18)](https://github.com/AGregDev/offhand/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-efe9de?style=flat-square&labelColor=1c1a18)](LICENSE)

<img src="docs/remote.jpg" width="30%" alt="The remote: shut down, restart, sleep, lock, volume and media keys"> <img src="docs/when.jpg" width="30%" alt="Shut down now, or in 30 minutes, 1 hour or 2 hours"> <img src="docs/countdown.jpg" width="30%" alt="The countdown, with Cancel">

</div>

## What it does

- **Power.** Shut down, restart or sleep, now or in 30 minutes, 1 hour or 2 hours. A countdown
  with Cancel comes first: 10 seconds for "Now", 3 for sleep. Lock is immediate.
- **Sound.** Volume, mute, previous, play or pause, next.
- **Nothing else.** No mouse or keyboard control, on purpose: whoever gets your key can turn the PC
  off, but cannot type on it.

It is about 400 KB on disk, uses about 4 MB of private memory, and no CPU while nobody uses it.

## Install

1. Download `Offhand-<version>.zip` from the [latest release](https://github.com/AGregDev/offhand/releases/latest)
   and extract it.
2. In that folder, run:

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File install.ps1
   ```

   Windows asks for permission once, to add a firewall rule for your local network.
3. Your browser shows a code. Scan it with your phone on the same Wi-Fi, then add the page to your
   home screen.

### Android app (optional)

The same remote with its own icon. It opens at once and says so when the PC is off.

1. On the phone, download `Offhand-<version>.apk` from the
   [latest release](https://github.com/AGregDev/offhand/releases/latest) and open it. Android asks you to
   allow installs from your browser, because the app is not from the Play Store.
2. Scan the code on the PC, tap **Use the Android app** on the page, then **Pair**.

It asks for no permission but network access, and it talks to nothing but your PC.

### Later

Offhand starts when you sign in. To pair another phone, open **Offhand** from the Start menu. To
update, run the new `install.ps1`. To remove everything, run `uninstall.ps1` in
`%LOCALAPPDATA%\Programs\Offhand`.

## Good to know

- Shutting down and restarting close every app, and **unsaved work is lost**. Nobody is at the PC to
  answer "this app is preventing shutdown".
- It cannot turn the PC on, and it runs only while you are signed in (a locked PC is fine).
- If your router gives the PC a new address, scan the code again. Reserving the address in the
  router avoids that.
- If the PC sleeps through a timer, the timer is dropped, so waking it never turns it off.

## Security

- Every action needs a random 128-bit key, made on your PC and carried by the code you scan.
- Only private network addresses are answered, and the firewall rule allows only your local network.
- The code is shown only to a browser on the PC itself.
- The connection is plain HTTP, because a browser cannot trust a certificate for a home PC. Someone who
  can already read traffic on your Wi-Fi could copy the key. Do not use it on public Wi-Fi.
- The Android app asks before it pairs with another PC, and only accepts private addresses.
- To unpair every phone, delete `%LOCALAPPDATA%\Offhand\key.txt`, sign out and in, and scan again.

## Build and test

Rust stable, on Windows. No Visual Studio is needed with the GNU toolchain.

```powershell
cargo build --release
cargo test
powershell -NoProfile -ExecutionPolicy Bypass -File qa\qa.ps1   # drives a harmless copy over HTTP
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install.ps1
```

The Android app needs a JDK and the Android SDK, but no Gradle:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File android\build.ps1   # dist\Offhand-<version>.apk
powershell -NoProfile -ExecutionPolicy Bypass -File qa\android.ps1      # drives it on an emulator
```

See [QA.md](QA.md) for what a release is checked against.
