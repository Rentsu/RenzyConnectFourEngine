package com.renzy.connectfour;

/** Reusable native engine. Call close() when the game session ends. */
public final class RenzyConnectFourEngine implements AutoCloseable {
    public static final long UNLIMITED_TIME = -1L;
    public static final int DEFAULT_CACHE_ENTRIES = 65_536;
    public static final int DEFAULT_ENDGAME_CELLS = 14;

    static {
        System.loadLibrary("renzy_connect_four");
        if (nativeApiVersion() != 1) {
            throw new UnsatisfiedLinkError("Incompatible Renzy Connect Four JNI API");
        }
    }

    private long handle;

    public RenzyConnectFourEngine() {
        this(DEFAULT_CACHE_ENTRIES);
    }

    public RenzyConnectFourEngine(int cacheEntries) {
        if (cacheEntries < 0 || cacheEntries > (1 << 20)) {
            throw new IllegalArgumentException("cacheEntries must be 0..1048576");
        }
        handle = nativeCreate(cacheEntries);
        if (handle == 0) {
            throw new IllegalStateException("Could not create native engine");
        }
    }

    public enum StopReason {
        COMPLETED, NODE_BUDGET, TIME_LIMIT
    }

    public enum Outcome {
        UNKNOWN, WIN, DRAW, LOSS
    }

    /** Same-depth engine review; UNKNOWN is reserved for older libraries. */
    public enum MoveQuality {
        UNKNOWN, BEST, EXCELLENT, GOOD, INACCURACY, MISTAKE, BLUNDER
    }

    public static final class SearchResult {
        public final int column;
        public final int score;
        public final int completedDepth;
        public final StopReason stopReason;
        public final Outcome outcome;
        public final int mateDistance;
        public final boolean fromOpeningBook;

        private SearchResult(long packed) {
            column = (int) (packed & 7L);
            completedDepth = (int) ((packed >>> 3) & 63L);
            stopReason = StopReason.values()[(int) ((packed >>> 9) & 3L)];
            outcome = Outcome.values()[(int) ((packed >>> 11) & 3L)];
            score = (int) (packed >>> 16);
            mateDistance = (int) ((packed >>> 48) & 63L);
            fromOpeningBook = (packed & (1L << 54)) != 0;
        }
    }

    /** One ranked root move, with a score-consistent continuation. */
    public static final class AnalysisLine {
        public final int column;
        public final int score;
        public final Outcome outcome;
        public final int mateDistance;
        public final MoveQuality quality;
        public final int scoreLoss;
        private final int[] pv;

        private AnalysisLine(long packed, long low, long high, int bestScore) {
            column = (int) (packed & 7L);
            score = (int) (packed >>> 17);
            scoreLoss = bestScore - score;
            quality = MoveQuality.values()[(int) ((packed >>> 49) & 7L)];
            outcome = Outcome.values()[(int) ((packed >>> 9) & 3L)];
            mateDistance = (int) ((packed >>> 11) & 63L);
            pv = new int[(int) ((packed >>> 3) & 63L)];
            for (int i = 0; i < pv.length; i++) {
                long word = i < 21 ? low : high;
                pv[i] = (int) ((word >>> (3 * (i % 21))) & 7L);
            }
        }

        /** Zero-based principal variation, including the root move. */
        public int[] getPv() {
            return pv.clone();
        }
    }

    /** Immutable snapshot; remains usable after another search or close(). */
    public static final class AnalysisResult {
        public final int fallbackColumn;
        public final int completedDepth;
        public final StopReason stopReason;
        public final long totalNodes;
        public final long cacheHits;
        public final long cacheCutoffs;
        private final AnalysisLine[] lines;

        private AnalysisResult(long header, long totalNodes, long cacheHits,
                long cacheCutoffs, AnalysisLine[] lines) {
            fallbackColumn = (int) (header & 7L);
            completedDepth = (int) ((header >>> 3) & 63L);
            stopReason = StopReason.values()[(int) ((header >>> 9) & 3L)];
            this.totalNodes = totalNodes;
            this.cacheHits = cacheHits;
            this.cacheCutoffs = cacheCutoffs;
            this.lines = lines;
        }

        public int getLineCount() {
            return lines.length;
        }

        public AnalysisLine getLine(int index) {
            return lines[index];
        }

        /**
         * Find a ranked move by zero-based column, or null if not returned.
         * Request seven lines to assess any legal move.
         */
        public AnalysisLine assessMove(int column) {
            if (column < 0 || column > 6) {
                throw new IllegalArgumentException("Columns must be 0..6");
            }
            for (AnalysisLine line : lines) {
                if (line.column == column) {
                    return line;
                }
            }
            return null;
        }

        public AnalysisLine[] getLines() {
            return lines.clone();
        }
    }

    public enum GamePlayer {
        RED, YELLOW
    }

    public enum GameOutcome {
        ONGOING, DRAW, RED_WIN, YELLOW_WIN
    }

    /** One played move; unknown ratings have no best column or scored depth. */
    public static final class ReviewedMove {
        public final int ply;
        public final GamePlayer player;
        public final int column;
        public final int bestColumn;
        public final int completedDepth;
        public final StopReason stopReason;
        public final MoveQuality quality;
        public final int bestScore;
        public final int playedScore;
        public final int scoreLoss;
        public final Outcome bestOutcome;
        public final int bestMateDistance;
        public final Outcome playedOutcome;
        public final int playedMateDistance;
        public final long totalNodes;

        private ReviewedMove(int ply, long packed, long nodes, int bestScore, int playedScore) {
            this.ply = ply;
            player = GamePlayer.values()[(int) ((packed >>> 3) & 1L)];
            column = (int) (packed & 7L);
            completedDepth = (int) ((packed >>> 4) & 63L);
            stopReason = StopReason.values()[(int) ((packed >>> 10) & 3L)];
            quality = MoveQuality.values()[(int) ((packed >>> 12) & 7L)];
            bestColumn = quality == MoveQuality.UNKNOWN ? -1 : (int) ((packed >>> 15) & 7L);
            this.bestScore = bestScore;
            this.playedScore = playedScore;
            scoreLoss = bestScore - playedScore;
            playedOutcome = Outcome.values()[(int) ((packed >>> 18) & 3L)];
            playedMateDistance = (int) ((packed >>> 20) & 63L);
            bestOutcome = Outcome.values()[(int) ((packed >>> 26) & 3L)];
            bestMateDistance = (int) ((packed >>> 28) & 63L);
            totalNodes = nodes;
        }

        public boolean isRated() {
            return quality != MoveQuality.UNKNOWN;
        }
    }

    /** Weighted accuracy of rated moves; -1 means no move was rated. */
    public static final class PlayerReview {
        public final int totalMoves;
        public final int ratedMoves;
        public final int unratedMoves;
        public final int accuracy;
        private final int[] qualityCounts;

        private PlayerReview(long packed) {
            totalMoves = (int) (packed & 63L);
            ratedMoves = (int) ((packed >>> 6) & 63L);
            unratedMoves = totalMoves - ratedMoves;
            int value = (int) ((packed >>> 48) & 127L);
            accuracy = value == 127 ? -1 : value;
            qualityCounts = new int[6];
            for (int i = 0; i < qualityCounts.length; i++) {
                qualityCounts[i] = (int) ((packed >>> (12 + 6 * i)) & 63L);
            }
        }

        public int getCount(MoveQuality quality) {
            return quality == MoveQuality.UNKNOWN ? unratedMoves
                    : qualityCounts[quality.ordinal() - 1];
        }

        /** Best, Excellent, Good, Inaccuracy, Mistake, Blunder. */
        public int[] getQualityCounts() {
            return qualityCounts.clone();
        }
    }

    /** Immutable review of the supplied legal history, even if unfinished. */
    public static final class GameReview {
        public final GameOutcome outcome;
        public final StopReason stopReason;
        public final long totalNodes;
        public final PlayerReview red;
        public final PlayerReview yellow;
        private final ReviewedMove[] moves;

        private GameReview(long packed, long nodes, PlayerReview red,
                PlayerReview yellow, ReviewedMove[] moves) {
            outcome = GameOutcome.values()[(int) ((packed >>> 6) & 3L)];
            stopReason = StopReason.values()[(int) ((packed >>> 8) & 3L)];
            totalNodes = nodes;
            this.red = red;
            this.yellow = yellow;
            this.moves = moves;
        }

        public int getMoveCount() {
            return moves.length;
        }

        /** Zero-based row index; the returned ply is one-based. */
        public ReviewedMove getMove(int index) {
            return moves[index];
        }

        public ReviewedMove[] getMoves() {
            return moves.clone();
        }
    }

    /**
     * Search zero-based move history. Returns null for terminal or impossible
     * histories. Depth zero is never requested; completed depth may be zero.
     * Time limits are cooperative. Call from a background thread.
     */
    public synchronized SearchResult search(int[] history, int maxDepth,
            long nodeBudget, long timeMillis, int endgameEmptyCells) {
        return searchInternal(history, maxDepth, nodeBudget, timeMillis, endgameEmptyCells, false);
    }

    /** True when the installed native library contains a validated book. */
    public static boolean hasOpeningBook() {
        try {
            return nativeHasOpeningBook() != 0;
        } catch (UnsatisfiedLinkError olderLibrary) {
            return false;
        }
    }

    /**
     * Opt into offline book moves where depth matches the bundled book.
     * Missing books, book misses and zero search limits use regular search.
     * Book results contain offline depth and score, not a live proof.
     */
    public synchronized SearchResult searchWithBook(int[] history, int maxDepth,
            long nodeBudget, long timeMillis, int endgameEmptyCells) {
        return searchInternal(history, maxDepth, nodeBudget, timeMillis, endgameEmptyCells, true);
    }

    public synchronized SearchResult searchWithBook(int[] history, int maxDepth,
            long nodeBudget, long timeMillis) {
        return searchWithBook(history, maxDepth, nodeBudget, timeMillis, DEFAULT_ENDGAME_CELLS);
    }

    private SearchResult searchInternal(int[] history, int maxDepth,
            long nodeBudget, long timeMillis, int endgameEmptyCells, boolean useBook) {
        requireOpen();
        PackedHistory packedHistory = packHistory(history, maxDepth, nodeBudget,
                timeMillis, endgameEmptyCells);

        long packed = useBook && hasOpeningBook()
                ? nativeSearchWithBook(handle, packedHistory.low, packedHistory.high, history.length,
                        maxDepth, nodeBudget, timeMillis, endgameEmptyCells)
                : nativeSearch(handle, packedHistory.low, packedHistory.high, history.length,
                        maxDepth, nodeBudget, timeMillis, endgameEmptyCells);
        return packed == -1L ? null : new SearchResult(packed);
    }

    public synchronized SearchResult search(int[] history, int maxDepth,
            long nodeBudget, long timeMillis) {
        return search(history, maxDepth, nodeBudget, timeMillis, DEFAULT_ENDGAME_CELLS);
    }

    /** True if the installed JNI library supports ranked move analysis. */
    public static boolean hasMultiPv() {
        try {
            return nativeHasMultiPv() != 0;
        } catch (UnsatisfiedLinkError olderLibrary) {
            return false;
        }
    }

    /** True if ranked analysis includes native move-quality labels. */
    public static boolean hasMoveQuality() {
        try {
            return nativeHasMultiPv() >= 2;
        } catch (UnsatisfiedLinkError olderLibrary) {
            return false;
        }
    }

    /**
     * Rank 1..7 legal moves, using one shared node/time budget for scoring and
     * PV reconstruction. Lines all have the same completed depth. At depth
     * zero there are no scored lines; fallbackColumn is still legal.
     * Returns null for terminal or impossible histories. Call on a worker
     * thread. Throws UnsupportedOperationException for older native libraries.
     */
    public synchronized AnalysisResult analyze(int[] history, int maxDepth,
            long nodeBudget, long timeMillis, int endgameEmptyCells, int maxLines) {
        requireOpen();
        PackedHistory packedHistory = packHistory(history, maxDepth, nodeBudget,
                timeMillis, endgameEmptyCells);
        if (maxLines < 1 || maxLines > 7) {
            throw new IllegalArgumentException("maxLines must be 1..7");
        }
        if (!hasMultiPv()) {
            throw new UnsupportedOperationException("MultiPV requires Build 019 or later");
        }

        long header = nativeAnalyze(handle, packedHistory.low, packedHistory.high,
                history.length, maxDepth, nodeBudget, timeMillis, endgameEmptyCells, maxLines);
        if (header == -1L) {
            return null;
        }
        try {
            int count = (int) ((header >>> 11) & 7L);
            AnalysisLine[] lines = new AnalysisLine[count];
            int bestScore = 0;
            for (int i = 0; i < count; i++) {
                long packed = readAnalysis(3, i);
                long low = readAnalysis(4, i);
                long high = readAnalysis(5, i);
                if (i == 0) {
                    bestScore = (int) (packed >>> 17);
                }
                lines[i] = new AnalysisLine(packed, low, high, bestScore);
            }
            return new AnalysisResult(header, readAnalysis(0, 0),
                    readAnalysis(1, 0), readAnalysis(2, 0), lines);
        } finally {
            nativeReleaseAnalysis(handle);
        }
    }

    public synchronized AnalysisResult analyze(int[] history, int maxDepth,
            long nodeBudget, long timeMillis, int maxLines) {
        return analyze(history, maxDepth, nodeBudget, timeMillis, DEFAULT_ENDGAME_CELLS, maxLines);
    }

    private long readAnalysis(int field, int index) {
        long value = nativeReadAnalysis(handle, field, index);
        if (value == -1L) {
            throw new IllegalStateException("Native analysis snapshot is unavailable");
        }
        return value;
    }

    /** True if the installed native library supports full history review. */
    public static boolean hasGameReview() {
        try {
            return nativeHasGameReview() != 0;
        } catch (UnsatisfiedLinkError olderLibrary) {
            return false;
        }
    }

    /**
     * Review all moves from an empty board. A completed match is valid.
     * Returns null for an impossible history. The node/time limits are shared
     * across the entire review, not applied separately to every position.
     * Call on a worker thread. Unrated rows retain the played column and ply.
     */
    public synchronized GameReview reviewGame(int[] history, int maxDepth,
            long nodeBudget, long timeMillis, int endgameEmptyCells) {
        requireOpen();
        PackedHistory packedHistory = packHistory(history, maxDepth, nodeBudget,
                timeMillis, endgameEmptyCells);
        if (!hasGameReview()) {
            throw new UnsupportedOperationException("Game review requires Build 021 or later");
        }
        long header = nativeReviewGame(handle, packedHistory.low, packedHistory.high,
                history.length, maxDepth, nodeBudget, timeMillis, endgameEmptyCells);
        if (header == -1L) {
            return null;
        }
        try {
            int count = (int) (header & 63L);
            ReviewedMove[] moves = new ReviewedMove[count];
            for (int i = 0; i < count; i++) {
                long packed = readGameReview(3, i);
                boolean rated = ((packed >>> 12) & 7L) != 0;
                int bestScore = rated ? (int) readGameReview(5, i) : 0;
                int playedScore = rated ? (int) readGameReview(6, i) : 0;
                moves[i] = new ReviewedMove(i + 1, packed, readGameReview(4, i),
                        bestScore, playedScore);
            }
            return new GameReview(header, readGameReview(0, 0),
                    new PlayerReview(readGameReview(1, 0)),
                    new PlayerReview(readGameReview(2, 0)), moves);
        } finally {
            nativeReleaseGameReview(handle);
        }
    }

    public synchronized GameReview reviewGame(int[] history, int maxDepth,
            long nodeBudget, long timeMillis) {
        return reviewGame(history, maxDepth, nodeBudget, timeMillis, DEFAULT_ENDGAME_CELLS);
    }

    private long readGameReview(int field, int index) {
        long value = nativeReadGameReview(handle, field, index);
        if (value == -1L) {
            throw new IllegalStateException("Native game review snapshot is unavailable");
        }
        return value;
    }

    private static final class PackedHistory {
        final long low;
        final long high;

        PackedHistory(long low, long high) {
            this.low = low;
            this.high = high;
        }
    }

    private static PackedHistory packHistory(int[] history, int maxDepth,
            long nodeBudget, long timeMillis, int endgameEmptyCells) {
        if (history == null || history.length > 42
                || maxDepth < 1 || maxDepth > 10 || nodeBudget < 0
                || timeMillis < -1 || endgameEmptyCells < 0 || endgameEmptyCells > 42) {
            throw new IllegalArgumentException("Invalid search arguments");
        }

        long low = 0L;
        long high = 0L;
        for (int i = 0; i < history.length; i++) {
            int column = history[i];
            if (column < 0 || column > 6) {
                throw new IllegalArgumentException("Columns must be 0..6");
            }
            if (i < 21) {
                low |= (long) column << (3 * i);
            } else {
                high |= (long) column << (3 * (i - 21));
            }
        }

        return new PackedHistory(low, high);
    }

    public synchronized void clearCache() {
        requireOpen();
        if (nativeClearCache(handle) == 0) {
            throw new IllegalStateException("Could not clear native engine cache");
        }
    }

    @Override
    public synchronized void close() {
        if (handle != 0L) {
            nativeDestroy(handle);
            handle = 0L;
        }
    }

    private void requireOpen() {
        if (handle == 0L) {
            throw new IllegalStateException("Engine is closed");
        }
    }

    private static native int nativeApiVersion();
    private static native int nativeHasOpeningBook();
    private static native int nativeHasGameReview();
    private static native long nativeReviewGame(long handle, long low, long high,
            int count, int maxDepth, long nodeBudget, long timeMillis,
            int endgameEmptyCells);
    private static native long nativeReadGameReview(long handle, int field, int index);
    private static native void nativeReleaseGameReview(long handle);
    private static native int nativeHasMultiPv();
    private static native long nativeAnalyze(long handle, long low, long high,
            int count, int maxDepth, long nodeBudget, long timeMillis,
            int endgameEmptyCells, int maxLines);
    private static native long nativeReadAnalysis(long handle, int field, int index);
    private static native void nativeReleaseAnalysis(long handle);
    private static native long nativeSearchWithBook(long handle, long low, long high,
            int count, int maxDepth, long nodeBudget, long timeMillis,
            int endgameEmptyCells);
    private static native long nativeCreate(int cacheEntries);
    private static native void nativeDestroy(long handle);
    private static native int nativeClearCache(long handle);
    private static native long nativeSearch(long handle, long low, long high,
            int count, int maxDepth, long nodeBudget, long timeMillis,
            int endgameEmptyCells);
}
