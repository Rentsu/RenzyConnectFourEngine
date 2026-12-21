import com.renzy.connectfour.RenzyConnectFourEngine;
import com.renzy.connectfour.RenzyConnectFourEngine.SearchResult;
import com.renzy.connectfour.RenzyConnectFourEngine.Outcome;
import com.renzy.connectfour.RenzyConnectFourEngine.StopReason;

public final class JniSmoke {
    private static void check(boolean condition, String message) {
        if (!condition) {
            throw new AssertionError(message);
        }
    }

    public static void main(String[] args) {
        RenzyConnectFourEngine engine = new RenzyConnectFourEngine();
        try {
            SearchResult win = engine.search(new int[] {0, 1, 0, 1, 0, 2},
                    8, 40_000, -1);
            check(win != null && win.column == 0, "immediate win");
            check(win.outcome == Outcome.WIN && win.mateDistance == 1, "mate proof");
            check(win.score > 0, "positive score");

            SearchResult loss = engine.search(new int[] {1, 0, 2, 0, 1, 0},
                    8, 40_000, -1);
            check(loss != null && loss.column == 0, "mandatory block");

            SearchResult fallback = engine.search(new int[0], 8, 0, -1);
            check(fallback != null && fallback.completedDepth == 0, "zero nodes");
            check(fallback.stopReason == StopReason.NODE_BUDGET, "node stop reason");

            SearchResult timed = engine.search(new int[0], 8, 40_000, 0);
            check(timed != null && timed.completedDepth == 0, "zero time");
            check(timed.stopReason == StopReason.TIME_LIMIT, "time stop reason");

            check(engine.search(new int[] {0, 1, 0, 1, 0, 1, 0}, 8, 40000, -1)
                    == null, "terminal history");
            check(engine.search(new int[] {0, 0, 0, 0, 0, 0, 0}, 8, 40000, -1)
                    == null, "overflowed column");

            String position = "5627243732711711123417762653";
            int[] history = new int[position.length()];
            for (int i = 0; i < history.length; i++) {
                history[i] = position.charAt(i) - '1';
            }
            SearchResult solved = engine.search(history, 10, 1000000, -1);
            check(solved != null && solved.outcome != Outcome.UNKNOWN, "two-word proof");
            check(solved.column >= 0 && solved.column < 7, "legal column range");
            engine.clearCache();
            SearchResult repeated = engine.search(history, 10, 1000000, -1);
            check(repeated != null && repeated.outcome == solved.outcome, "cache reset");
            check(repeated.score == solved.score, "stable score");

            try (RenzyConnectFourEngine other = new RenzyConnectFourEngine(0)) {
                check(other.search(new int[0], 2, 128, -1) != null, "independent engine");
            }
        } finally {
            engine.close();
            engine.close();
        }
        try {
            engine.search(new int[0], 2, 128, -1);
            throw new AssertionError("closed engine accepted a search");
        } catch (IllegalStateException expected) {
            // Expected.
        }
        System.out.println("JNI smoke checks passed");
    }
}
