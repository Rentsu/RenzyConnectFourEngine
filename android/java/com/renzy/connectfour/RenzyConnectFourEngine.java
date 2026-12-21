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

    public static final class SearchResult {
        public final int column;
        public final int score;
        public final int completedDepth;
        public final StopReason stopReason;
        public final Outcome outcome;
        public final int mateDistance;

        private SearchResult(long packed) {
            column = (int) (packed & 7L);
            completedDepth = (int) ((packed >>> 3) & 63L);
            stopReason = StopReason.values()[(int) ((packed >>> 9) & 3L)];
            outcome = Outcome.values()[(int) ((packed >>> 11) & 3L)];
            score = (int) (packed >>> 16);
            mateDistance = (int) ((packed >>> 48) & 63L);
        }
    }

    /**
     * Search zero-based move history. Returns null for terminal or impossible
     * histories. Depth zero is never requested; completed depth may be zero.
     * Time limits are cooperative. Call from a background thread.
     */
    public synchronized SearchResult search(int[] history, int maxDepth,
            long nodeBudget, long timeMillis, int endgameEmptyCells) {
        requireOpen();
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

        long packed = nativeSearch(handle, low, high, history.length,
                maxDepth, nodeBudget, timeMillis, endgameEmptyCells);
        return packed == -1L ? null : new SearchResult(packed);
    }

    public synchronized SearchResult search(int[] history, int maxDepth,
            long nodeBudget, long timeMillis) {
        return search(history, maxDepth, nodeBudget, timeMillis, DEFAULT_ENDGAME_CELLS);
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
    private static native long nativeCreate(int cacheEntries);
    private static native void nativeDestroy(long handle);
    private static native int nativeClearCache(long handle);
    private static native long nativeSearch(long handle, long low, long high,
            int count, int maxDepth, long nodeBudget, long timeMillis,
            int endgameEmptyCells);
}
