import com.renzy.connectfour.RenzyConnectFourEngine;
import com.renzy.connectfour.RenzyConnectFourEngine.AnalysisLine;
import com.renzy.connectfour.RenzyConnectFourEngine.AnalysisResult;
import com.renzy.connectfour.RenzyConnectFourEngine.Outcome;
import com.renzy.connectfour.RenzyConnectFourEngine.MoveQuality;
import com.renzy.connectfour.RenzyConnectFourEngine.StopReason;

public final class JniMultiPvSmoke {
    private static void check(boolean condition, String message) {
        if (!condition) {
            throw new AssertionError(message);
        }
    }

    private static int[] decode(String moves) {
        int[] history = new int[moves.length()];
        for (int i = 0; i < history.length; i++) {
            history[i] = moves.charAt(i) - '0';
        }
        return history;
    }

    private static void validate(int[] history, AnalysisResult result) {
        check(result != null, "nonterminal result");
        check(result.cacheCutoffs <= result.cacheHits && result.cacheHits <= result.totalNodes,
                "counter ranges");
        int previous = Integer.MAX_VALUE;
        boolean[] seen = new boolean[7];
        for (AnalysisLine line : result.getLines()) {
            check(line.column >= 0 && line.column < 7, "column range");
            check(!seen[line.column], "unique root column");
            seen[line.column] = true;
            check(previous >= line.score, "descending score");
            previous = line.score;
            int[] pv = line.getPv();
            check(pv.length >= 1 && pv.length <= result.completedDepth, "PV length");
            check(pv[0] == line.column, "PV starts with root column");
            int[] heights = new int[7];
            for (int column : history) {
                heights[column]++;
            }
            for (int column : pv) {
                check(column >= 0 && column < 7, "PV column range");
                check(++heights[column] <= 6, "PV gravity and capacity");
            }
        }
        if (result.getLineCount() != 0) {
            check(result.fallbackColumn == result.getLine(0).column, "selected best column");
        }
    }

    public static void main(String[] args) {
        if (args.length > 0 && "legacy".equals(args[0])) {
            check(!RenzyConnectFourEngine.hasMultiPv(), "legacy capability");
            check(!RenzyConnectFourEngine.hasMoveQuality(), "legacy quality capability");
            try (RenzyConnectFourEngine legacy = new RenzyConnectFourEngine()) {
                check(legacy.search(new int[0], 2, 10000, -1) != null, "legacy search");
                try {
                    legacy.analyze(new int[0], 2, 10000, -1, 3);
                    throw new AssertionError("legacy analysis accepted");
                } catch (UnsupportedOperationException expected) {
                    // Older libraries retain regular search support.
                }
            }
            System.out.println("JNI MultiPV legacy compatibility passed");
            return;
        }

        if (args.length > 0 && "quality-legacy".equals(args[0])) {
            check(RenzyConnectFourEngine.hasMultiPv(), "Build 019 MultiPV capability");
            check(!RenzyConnectFourEngine.hasMoveQuality(), "Build 019 no quality capability");
            try (RenzyConnectFourEngine legacy = new RenzyConnectFourEngine()) {
                AnalysisResult report = legacy.analyze(new int[0], 4, 100000, -1, 0, 7);
                validate(new int[0], report);
                for (AnalysisLine line : report.getLines()) {
                    check(line.quality == MoveQuality.UNKNOWN, "old library label is unknown");
                    check(line.scoreLoss == report.getLine(0).score - line.score,
                            "old library score loss");
                }
            }
            System.out.println("JNI Build 019 quality compatibility passed");
            return;
        }

        check(RenzyConnectFourEngine.hasMultiPv(), "MultiPV capability");
        check(RenzyConnectFourEngine.hasMoveQuality(), "quality capability");
        RenzyConnectFourEngine engine = new RenzyConnectFourEngine();
        AnalysisResult saved;
        try {
            int[] empty = new int[0];
            AnalysisResult all = engine.analyze(empty, 4, 100000, -1, 0, 7);
            validate(empty, all);
            check(all.completedDepth == 4 && all.getLineCount() == 7, "all root moves");
            check(all.stopReason == StopReason.COMPLETED, "completed search");
            for (AnalysisLine line : all.getLines()) {
                check(line.quality != MoveQuality.UNKNOWN, "native quality");
                check(line.scoreLoss == all.getLine(0).score - line.score, "raw score loss");
                check(all.assessMove(line.column) == line, "review by column");
                if (line.scoreLoss == 0) {
                    check(line.quality == MoveQuality.BEST, "tied best quality");
                }
            }
            check(all.getLine(0).score == engine.search(empty, 4, 100000, -1, 0).score,
                    "single-move score parity");
            saved = engine.analyze(empty, 4, 100000, -1, 0, 3);
            validate(empty, saved);
            check(saved.getLineCount() == 3, "top three");
            int omitted = all.getLine(6).column;
            check(saved.assessMove(omitted) == null, "omitted move has no review");
            for (int i = 0; i < 3; i++) {
                check(saved.getLine(i).column == all.getLine(i).column, "same ranked column");
                check(saved.getLine(i).score == all.getLine(i).score, "same ranked score");
            }
            int[] copy = saved.getLine(0).getPv();
            copy[0] = -1;
            check(saved.getLine(0).getPv()[0] >= 0, "defensive PV copy");
            AnalysisLine[] lines = saved.getLines();
            lines[0] = null;
            check(saved.getLine(0) != null, "defensive lines copy");

            int[] winHistory = {0, 1, 0, 1, 0, 2};
            AnalysisResult win = engine.analyze(winHistory, 4, 100000, -1, 0, 7);
            validate(winHistory, win);
            check(win.getLine(0).column == 0 && win.getLine(0).score == 99999,
                    "immediate win score");
            check(win.getLine(0).outcome == Outcome.WIN && win.getLine(0).mateDistance == 1,
                    "mate proof");
            check(win.getLine(0).getPv().length == 1, "terminal PV");
            check(win.getLineCount() == 7, "alternative moves retained");
            check(win.assessMove(0).quality == MoveQuality.BEST, "winning move quality");

            int[] threatened = {1, 0, 2, 0, 1, 0};
            AnalysisResult loss = engine.analyze(threatened, 4, 100000, -1, 0, 7);
            validate(threatened, loss);
            AnalysisLine last = loss.getLine(loss.getLineCount() - 1);
            check(last.score == -99998 && last.outcome == Outcome.LOSS && last.mateDistance == 2,
                    "signed score and loss distance");
            check(loss.getLine(0).column == 0, "mandatory block");
            AnalysisResult review = engine.analyze(threatened, 2, 100000, -1, 0, 7);
            check(review.assessMove(0).quality == MoveQuality.BEST, "best block");
            check(review.assessMove(1).quality == MoveQuality.BLUNDER, "missed block");
            check(review.assessMove(1).scoreLoss > 0, "positive loss");

            AnalysisResult budget = engine.analyze(winHistory, 8, 0, -1, 0, 3);
            check(budget.getLineCount() == 0 && budget.completedDepth == 0,
                    "budget does not return unscored lines");
            check(budget.assessMove(0) == null, "unscored fallback has no review");
            check(budget.totalNodes == 0 && budget.fallbackColumn == 0
                    && budget.stopReason == StopReason.NODE_BUDGET, "zero budget fallback");
            AnalysisResult timed = engine.analyze(empty, 8, 100000, 0, 0, 3);
            check(timed.getLineCount() == 0 && timed.stopReason == StopReason.TIME_LIMIT,
                    "zero time fallback");

            int[] late = decode("15315642026425334503106546664320522031");
            AnalysisResult exact = engine.analyze(late, 1, 100000, -1, 4, 7);
            validate(late, exact);
            check(exact.completedDepth == 4, "two-word exact history");
            for (AnalysisLine line : exact.getLines()) {
                check(line.outcome != Outcome.UNKNOWN, "exact alternative");
            }
            check(engine.analyze(new int[] {0, 1, 0, 1, 0, 1, 0}, 4, 100000, -1, 3) == null,
                    "terminal history");
            check(engine.analyze(new int[] {0, 0, 0, 0, 0, 0, 0}, 4, 100000, -1, 3) == null,
                    "impossible history");
            try {
                engine.analyze(empty, 4, 100000, -1, 8);
                throw new AssertionError("invalid line count accepted");
            } catch (IllegalArgumentException expected) {
                // Expected.
            }
            engine.clearCache();
            try (RenzyConnectFourEngine other = new RenzyConnectFourEngine(0)) {
                AnalysisResult independent = other.analyze(empty, 4, 100000, -1, 0, 3);
                check(independent.getLine(0).score == saved.getLine(0).score,
                        "independent no-cache session");
            }
            check(engine.search(empty, 4, 100000, -1) != null, "search after analysis");
        } finally {
            engine.close();
            engine.close();
        }
        check(saved.getLineCount() == 3 && saved.getLine(0).getPv().length == 4,
                "Java result survives closed native session");
        try {
            engine.analyze(new int[0], 4, 100000, -1, 3);
            throw new AssertionError("closed engine accepted analysis");
        } catch (IllegalStateException expected) {
            // Expected.
        }
        System.out.println("JNI MultiPV smoke checks passed");
    }
}
