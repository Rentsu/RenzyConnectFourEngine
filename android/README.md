# Android integration

The Android workflow produces **arm64-v8a** only (API 23+). There is no
ARMv7, x86 or x86_64 Android binary. Download the artifact named
`renzy-connect-four-android-arm64-v8a` from a successful Android ARM64
workflow run.

## Verify the package (Build 030 RC 1)

The ARM64 artifact includes `BUILD_INFO.txt` (source commit, JNI ABI,
minimum Android API, toolchain and opening-book hash), `SHA256SUMS.txt`, the
C ABI header and the exact-commit source archive. No APK is included. From the extracted directory run
`sha256sum -c SHA256SUMS.txt` to check the files before importing them. This
checks integrity, not a cryptographic release signature. Import the wrapper
and shared library from the same build. Renzy Arcade's source integration
is verified separately by its Connect Four integration workflow.
See the included `RELEASE_CANDIDATE.md` for physical-device acceptance checks.

## Installation

- Copy `jniLibs/arm64-v8a/librenzy_connect_four.so` into your Android project's
  `app/src/main/jniLibs/arm64-v8a/` directory (or your builder's equivalent).
- Copy `java/com/renzy/connectfour/RenzyConnectFourEngine.java` into the Java
  source root, preserving its package name.
- If minifying, include `consumer-rules.pro` in the application's R8 rules.
- Restrict the app's ABI filters to `arm64-v8a` if all its other libraries support it.

## Use

```java
import com.renzy.connectfour.RenzyConnectFourEngine;

// Keep one engine for the lifetime of a game screen or worker.
RenzyConnectFourEngine engine = new RenzyConnectFourEngine();

// On a background thread, using a snapshot of the move history:
int[] history = {3, 2, 3, 2};
RenzyConnectFourEngine.SearchResult result =
        engine.search(history, 8, 40_000, 150);
if (result != null) {
    int aiColumn = result.column; // Zero-based, 0..6.
    // Post this result to the UI thread; discard it if the game has changed.
}

// After the last search finishes, release the native cache:
engine.close();
```

Use depth 1–10, a nonnegative node budget, and a time limit in milliseconds
(`-1` disables the time limit). The optional fifth argument is the exact
endgame threshold (0 disables automatic proof, up to 42 enables it earlier).
The engine returns a legal fallback if a limit is reached before depth 1.
A null result denotes an impossible or terminal history; malformed arguments
throw IllegalArgumentException. A closed engine cannot be reused. Search and
close are synchronized; close waits for the active search, so do not call it
on the UI thread if a long search is running.

Scores are from the side-to-move perspective. A depth-zero score is unknown.
The outcome field distinguishes proven wins, draws and losses from unknown
results; mateDistance counts individual moves for wins and losses only.

## 16 KiB pages

The workflow uses NDK r30, explicit linker alignment flags and an AArch64 ELF
LOAD-segment check. This tests the native binary, not the completed APK.
The application must also package all native libraries with appropriate
alignment and be tested on an Android device or emulator with 16 KiB pages.
See [Android's page-size guidance](https://developer.android.com/guide/practices/page-sizes).

The Rust library is also exercised through real JNI on a desktop JVM in CI;
that does not constitute an Android device runtime test.

## Optional embedded opening book (Build 016)

Android ARM64 artifacts now embed the engine-generated depth-8, five-ply
opening book in the same shared library. No separate asset or second native
library is needed. The normal `search()` behavior is unchanged, including
when using a Build 011 Java wrapper. The newer Java wrapper can opt in:

```java
RenzyConnectFourEngine.SearchResult result =
        engine.searchWithBook(history, 8, 40_000, 150);
if (result != null && result.fromOpeningBook) {
    // Precomputed recommendation. No live search nodes were visited.
}
```

Use `RenzyConnectFourEngine.hasOpeningBook()` to check availability. A missing
book, older compatible JNI library, mismatched depth, zero search limit, or
position outside coverage falls back to ordinary search. Book recommendations
carry offline depth and score, not a live mate proof. On book hits the node
budget is not consumed; time limits remain cooperative. First access validates
the embedded data, so call these methods from the game worker thread.
An offline fixed-depth book can be stronger than budget-limited live search.

For a local build, generate the book first, then pass its absolute path through
`RENZY_C4_BOOK_PATH` when compiling the shared library. Without the variable
the library contains no book. The build script copies the file into Cargo's
output directory, preserving a dependency-free Rust crate.

Renzy Arcade's existing source integration is unchanged until the new wrapper
and binary are explicitly imported and `searchWithBook` is selected.


## MultiPV analysis (Build 019)

A matching Build 019 wrapper and ARM64 shared library expose ranked moves,
scores, and optimal continuations using the same native session:

```java
if (RenzyConnectFourEngine.hasMultiPv()) {
    RenzyConnectFourEngine.AnalysisResult analysis =
            engine.analyze(history, 8, 100_000, 150, 0, 3);
    if (analysis != null) {
        for (RenzyConnectFourEngine.AnalysisLine line : analysis.getLines()) {
            int column = line.column;
            int score = line.score;
            int[] pv = line.getPv(); // Zero-based columns, root move  first.
            // Render ranked moves and hints on the UI thread.
        }
        int legalFallback = analysis.fallbackColumn;
    }
}
```

Arguments after the history are depth (1–10), node budget, time in ms,
exact endgame threshold (0 disables automatic extension), and line count
(1–7). An overload omits the threshold and uses the default of 14.
Analysis evaluates all legal root moves before selecting the requested
number; fewer lines may be available if columns are full. All lines are
from the same completed depth. A depth-zero result contains no scored lines
and a legal fallback column; otherwise fallbackColumn is the top-ranked
move. Scores, outcome and mate distance are relative to the original side
to move. The result also exposes totalNodes, cacheHits, cacheCutoffs,
completedDepth and stopReason.

Like regular search, analysis is synchronized and must run on a worker
thread. It can require more nodes than single-move search, and does not use
the opening book. Copy the returned Java result to the UI thread only if the
board is still current. Results are immutable snapshots and may be retained
after subsequent searches or close(); array getters return copies. Native
snapshots are released immediately after decoding. No extra libraries or
JNI array pointers are required.

The JNI API version stays 1; existing search and opening-book methods keep
their existing formats. When a compatible older native library is installed,
hasMultiPv() returns false and analyze() throws UnsupportedOperationException;
normal search remains available. Renzy Arcade itself is unchanged until the
updated wrapper and binary are imported and the app calls analyze().


## Move quality review (Build 020)

Request all seven lines to evaluate any legal move. Pass the history **before**
the played move, not after it:

```java
if (RenzyConnectFourEngine.hasMoveQuality()) {
    RenzyConnectFourEngine.AnalysisResult review =
            engine.analyze(history, 8, 100_000, 150, 0, 7);
    if (review != null) {
        RenzyConnectFourEngine.AnalysisLine played =
                review.assessMove(playedColumn);
        if (played != null) {
            RenzyConnectFourEngine.MoveQuality quality = played.quality;
            int loss = played.scoreLoss;
            // Render the label and score loss on the UI thread.
        }
    }
}
```

Quality values are BEST, EXCELLENT, GOOD, INACCURACY, MISTAKE and BLUNDER.
The native engine compares scores from the same completed depth and applies
mate-aware rules. See the root README for thresholds and limitations.
Each line includes its quality and raw scoreLoss; no additional search or
JNI calls are required to review a returned move. An omitted move or
depth-zero result returns null from assessMove(). An invalid column throws.

Build 019 libraries still provide MultiPV and scoreLoss, but quality is
UNKNOWN and hasMoveQuality() returns false. Older libraries without MultiPV
continue to support regular search. The JNI ABI version and old methods
remain unchanged. These review labels are not calibrated Elo or perfect-play
judgments, and do not change the normal opponent AI.


## Full game review (Build 021)

Use a legal game history from the empty board. Completed matches and unfinished
games are both valid inputs. Run the review on a background worker:

```java
if (RenzyConnectFourEngine.hasGameReview()) {
    RenzyConnectFourEngine.GameReview review =
            engine.reviewGame(history, 8, 2_000_000, 1500, 0);
    if (review != null) {
        int redAccuracy = review.red.accuracy;
        int yellowAccuracy = review.yellow.accuracy;
        for (RenzyConnectFourEngine.ReviewedMove move : review.getMoves()) {
            if (move.isRated()) {
                // Display move.quality, move.bestColumn, move.scoreLoss, etc.
            } else {
                // Display the played move as unrated.
            }
        }
    }
}
```

Arguments are history, per-move depth, total node budget, total cooperative
time limit in milliseconds and exact endgame threshold. The overload without
the threshold uses 14. The total budgets are divided among the remaining moves,
with unused shares redistributed. A null result denotes an impossible history.
The full result has the final board outcome, shared total node count and
aggregate stop reason. Each move has its one-based ply, zero-based columns,
player, score loss, proof outcomes, completed depth and stop reason. For
unrated rows bestColumn is -1, completedDepth is zero, quality is UNKNOWN
and scores are unknown (represented by zero).

Each player summary has totalMoves, ratedMoves, unratedMoves, accuracy
(0–100, or -1 when no moves were rated) and a defensive copy of the six
quality counts. Accuracy is the rounded weighted mean described in the root
README. Treat it as a heuristic index and always display rated coverage.

Java results are copied from a bounded native snapshot and remain valid after
the engine closes. Older compatible native libraries support their existing
APIs; hasGameReview() is false and reviewGame() throws
UnsupportedOperationException. Renzy Arcade itself still requires importing
the new wrapper and ARM64 binary and adding its game-review screen.


## Build 022 review optimization

Existing `reviewGame()` calls now use native score-only analysis, avoiding
PV reconstruction that is not part of a game-review result. All root moves
still receive full-window scores at each completed depth. The same-depth
quality and accuracy rules are unchanged; finite budgets may complete
different depths. The single-position `analyze()` API still supplies PVs.
No Java source change or new JNI symbol is required.
