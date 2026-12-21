# AGENTS.md

## Scope

- Independent standard 7 × 6 Connect Four engine written in Rust. Keep it dependency-free unless a justified change is approved. App screens and APK distribution belong to Renzy-Arcade, not this repository.
- Android target is arm64-v8a only, with a matching C ABI, Java JNI wrapper, source pin, 16 KiB ELF alignment checks and engine-only artifacts.
- Keep existing public APIs and JNI lifecycle compatible. Preserve desktop/host builds. Do not add ARMv7 or Pons.

## Search and difficulty

- Preserve legal move generation, terminal detection, bitboard invariants, mirror correctness, transposition-table bounds and node/time accounting.
- Return a legal fallback when interrupted; retain the last fully completed iteration. Never confuse bounded exact-search requests with guaranteed perfect play.
- Keep existing standalone difficulty API names compatible; Renzy Arcade maps its own five labels (Easy, Normal, Hard, Expert, Impossible) and budgets in the integration layer.
- Easy and Normal should be appropriate for casual players. Opening-book lookup must not bypass reduced gameplay budgets; avoid overengineering lower levels.
- Benchmark search changes against a pinned baseline with equal budgets, repeatable seeds, and independent correctness checks. Keep experimental heuristics opt-in until evidence supports new defaults.

## Build and integration

- Read current README, `android/README.md`, release-candidate notes and CI workflows before changes.
- Run relevant Rust tests, release benchmarks, C ABI and JNI lifecycle checks; verify ARM64 package, source metadata and checksums when changing integration.
- Do not publish APKs from this repository. Changes to the Arcade engine pin or bundled library are separate integration work.
- Follow direct-to-main workflow when authorized; inspect head, preserve unrelated changes, commit descriptively and check Actions. Link verified results and distinguish host tests from physical-device execution.
