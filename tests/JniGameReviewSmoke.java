import com.renzy.connectfour.RenzyConnectFourEngine;
import com.renzy.connectfour.RenzyConnectFourEngine.GameReview;
import com.renzy.connectfour.RenzyConnectFourEngine.GameOutcome;
import com.renzy.connectfour.RenzyConnectFourEngine.GamePlayer;
import com.renzy.connectfour.RenzyConnectFourEngine.MoveQuality;
import com.renzy.connectfour.RenzyConnectFourEngine.PlayerReview;
import com.renzy.connectfour.RenzyConnectFourEngine.ReviewedMove;
import com.renzy.connectfour.RenzyConnectFourEngine.StopReason;

public final class JniGameReviewSmoke {
    private static void check(boolean condition, String description) {
        if (!condition) {
            throw new AssertionError(description);
        }
    }

    private static void checkSummary(PlayerReview summary) {
        int[] counts = summary.getQualityCounts();
        int[] weights = {100, 95, 85, 65, 35, 0};
        int total = 0;
        int weighted = 0;
        for (int i = 0; i < counts.length; i++) {
            total += counts[i];
            weighted += counts[i] * weights[i];
        }
        check(total == summary.ratedMoves, "quality histogram");
        check(summary.ratedMoves + summary.unratedMoves == summary.totalMoves, "coverage");
        check(summary.getCount(MoveQuality.UNKNOWN) == summary.unratedMoves, "unknown count");
        int accuracy = total == 0 ? -1 : (weighted + total / 2) / total;
        check(summary.accuracy == accuracy, "weighted accuracy");
        counts[0] = -1;
        check(summary.getQualityCounts()[0] >= 0, "defensive counts");
    }

    public static void main(String[] args) {
        if (args.length > 0 && "legacy".equals(args[0])) {
            check(!RenzyConnectFourEngine.hasGameReview(), "legacy capability");
            try (RenzyConnectFourEngine old = new RenzyConnectFourEngine()) {
                check(old.search(new int[0], 2, 10000, -1) != null, "legacy search");
                try {
                    old.reviewGame(new int[0], 2, 10000, -1);
                    throw new AssertionError("legacy game review accepted");
                } catch (UnsupportedOperationException expected) {
                    // Expected.
                }
            }
            System.out.println("JNI legacy game review compatibility passed");
            return;
        }

        check(RenzyConnectFourEngine.hasGameReview(), "game review capability");
        int[] history = {0, 1, 0, 1, 0, 1, 0};
        GameReview saved;
        RenzyConnectFourEngine engine = new RenzyConnectFourEngine();
        try {
            saved = engine.reviewGame(history, 4, 1000000, -1, 0);
            check(saved != null && saved.getMoveCount() == 7, "complete game review");
            check(saved.outcome == GameOutcome.RED_WIN, "terminal outcome");
            check(saved.stopReason == StopReason.COMPLETED, "completed search");
            check(saved.red.totalMoves == 4 && saved.yellow.totalMoves == 3, "player turns");
            check(saved.red.ratedMoves == 4 && saved.yellow.ratedMoves == 3, "all moves rated");
            checkSummary(saved.red);
            checkSummary(saved.yellow);
            long nodes = 0;
            for (int i = 0; i < history.length; i++) {
                ReviewedMove move = saved.getMove(i);
                check(move.column == history[i] && move.ply == i + 1, "ordered move");
                check(move.player == (i % 2 == 0 ? GamePlayer.RED : GamePlayer.YELLOW),
                        "player");
                check(move.isRated() && move.completedDepth == 4, "completed depth");
                check(move.scoreLoss == move.bestScore - move.playedScore, "signed scores");
                nodes += move.totalNodes;
            }
            check(saved.getMove(5).quality == MoveQuality.BLUNDER, "missed block");
            check(saved.getMove(6).quality == MoveQuality.BEST, "winning move");
            check(nodes == saved.totalNodes && nodes <= 1000000, "shared node budget");
            ReviewedMove[] returned = saved.getMoves();
            returned[0] = null;
            check(saved.getMove(0) != null, "defensive review copy");

            GameReview zero = engine.reviewGame(history, 8, 0, -1, 0);
            check(zero.getMoveCount() == 7 && zero.totalNodes == 0, "zero nodes");
            check(zero.stopReason == StopReason.NODE_BUDGET, "node stop");
            check(zero.red.accuracy == -1 && zero.yellow.accuracy == -1, "unknown accuracy");
            for (ReviewedMove move : zero.getMoves()) {
                check(!move.isRated() && move.bestColumn == -1 && move.completedDepth == 0,
                        "unrated row");
            }

            GameReview timed = engine.reviewGame(history, 8, 100000, 0, 0);
            check(timed.totalNodes == 0 && timed.stopReason == StopReason.TIME_LIMIT,
                    "shared zero time");
            GameReview partial = engine.reviewGame(new int[] {3, 2, 3}, 3, 100000, -1, 0);
            check(partial.outcome == GameOutcome.ONGOING, "partial game");
            check(partial.red.totalMoves == 2 && partial.yellow.totalMoves == 1, "odd ply");
            GameReview empty = engine.reviewGame(new int[0], 3, 0, -1, 0);
            check(empty.getMoveCount() == 0 && empty.red.accuracy == -1, "empty game");

            check(engine.reviewGame(new int[] {0, 1, 0, 1, 0, 1, 0, 2}, 4, 0, -1) == null,
                    "post-terminal move invalid");
            check(engine.reviewGame(new int[] {0, 0, 0, 0, 0, 0, 0}, 4, 0, -1) == null,
                    "full column invalid");
            String late = "15315642026425334503106546664320522031";
            int[] longHistory = new int[late.length()];
            for (int i = 0; i < longHistory.length; i++) {
                longHistory[i] = late.charAt(i) - '0';
            }
            GameReview longReview = engine.reviewGame(longHistory, 1, 10000, -1, 0);
            check(longReview.getMoveCount() == late.length(), "two-word history");
            check(longReview.getMove(37).column == longHistory[37], "high history word");
            check(engine.search(new int[0], 2, 10000, -1) != null, "search after review");
        } finally {
            engine.close();
        }
        check(saved.getMoveCount() == 7 && saved.red.accuracy >= 0, "snapshot after close");
        try {
            engine.reviewGame(history, 4, 10000, -1);
            throw new AssertionError("closed engine accepted game review");
        } catch (IllegalStateException expected) {
            // Expected.
        }
        System.out.println("JNI game review smoke checks passed");
    }
}
