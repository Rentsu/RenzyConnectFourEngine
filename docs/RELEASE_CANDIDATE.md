# Renzy Connect Four Engine — Build 030 RC 1

This is an engine-only test candidate for Renzy Arcade integration, not an
Android application or a signed public release. It preserves JNI API 1,
the original search defaults and the 16-byte cache layout. The experimental
search policies remain opt-in.

## Package contents

- ARM64-v8a shared library (Android API 23+, 16 KiB ELF LOAD alignment)
- Matching dependency-free Java JNI source and consumer R8 rules
- C ABI header and exported symbol list
- Source archive generated from the exact checked-out Git commit
- Build metadata, including the Rust/NDK toolchain and generated book hash
- SHA-256 checksums for every package file

Extract the CI artifact and run `sha256sum --check SHA256SUMS.txt`.
The checksum verifies package integrity, not a signed release identity.
The engine is not a standalone APK. Import the native library and JNI
wrapper into Renzy Arcade, or use its pinned integration workflow.

## Release gate

Automated verification (see the workflow runs for the exact commit):

- Rust tests, formatting, Clippy, C ABI and real desktop JNI smoke tests
- Benchmark invariants and opening-book validation
- ARM64 ELF architecture, alignment, required symbols and package integrity
- Exact source archive commit and byte-identical API files

Before distribution, confirm the engine's redistribution terms and include
the applicable notices. The candidate does not select a new license or
publish a new GitHub Release.

## Physical Android acceptance (not covered by desktop CI)

Use a test installation of Renzy Arcade, not a separate engine APK:

- [ ] Play a complete game at Easy, Medium and Hard; verify legal AI moves.
- [ ] Test Medium from an empty board and from a position outside the book.
- [ ] Leave the screen during a Hard search; reopen a fresh game.
- [ ] Pause/resume and restore a saved game without duplicate AI moves.
- [ ] Test the compact variant without Rust and verify Java/Pons fallback.
- [ ] Check app responsiveness and JNI errors on a physical ARM64 device.
- [ ] Validate installed APK alignment and run on a 16 KiB Android device
      or emulator if available.

Record the device model, Android version, app build and engine source commit
for any failure. Roll back by restoring the last known-good pinned engine
and matching Java wrapper (or use the existing Java-only variant).
