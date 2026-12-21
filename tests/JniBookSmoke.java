import com.renzy.connectfour.RenzyConnectFourEngine;
import com.renzy.connectfour.RenzyConnectFourEngine.SearchResult;
import com.renzy.connectfour.RenzyConnectFourEngine.Outcome;
import com.renzy.connectfour.RenzyConnectFourEngine.StopReason;

public final class JniBookSmoke {
    private static void check(boolean condition, String message) {
        if (!condition) {
            throw new AssertionError(message);
        }
    }

    public static void main(String[] args) {
        boolean expected = args.length == 1 && args[0].equals("book");
        check(RenzyConnectFourEngine.hasOpeningBook() == expected, "book availability");
        try (RenzyConnectFourEngine engine = new RenzyConnectFourEngine()) {
            SearchResult opening = engine.searchWithBook(new int[] {0}, 8, 40_000, -1);
            check(opening != null && opening.fromOpeningBook == expected, "opening hit");
            if (expected) {
                SearchResult mirrored = engine.searchWithBook(new int[] {6}, 8, 40_000, -1);
                check(mirrored != null && mirrored.fromOpeningBook, "mirrored hit");
                check(opening.column + mirrored.column == 6, "mirror move");
                check(opening.score == mirrored.score, "mirror score");
                check(opening.completedDepth == 8 && opening.outcome == Outcome.UNKNOWN,
                        "offline depth, no live proof");
            }
            SearchResult regular = engine.search(new int[] {0}, 8, 40_000, -1);
            check(regular != null && !regular.fromOpeningBook, "opt-in only");
            SearchResult wrongDepth = engine.searchWithBook(new int[0], 6, 12_000, -1);
            check(wrongDepth != null && !wrongDepth.fromOpeningBook, "depth mismatch");
            SearchResult noNodes = engine.searchWithBook(new int[0], 8, 0, -1);
            check(noNodes != null && !noNodes.fromOpeningBook
                    && noNodes.stopReason == StopReason.NODE_BUDGET, "zero budget");
            SearchResult noTime = engine.searchWithBook(new int[0], 8, 40_000, 0);
            check(noTime != null && !noTime.fromOpeningBook
                    && noTime.stopReason == StopReason.TIME_LIMIT, "zero time");
            SearchResult miss = engine.searchWithBook(new int[] {0, 1, 0, 1, 0, 2},
                    8, 40_000, -1);
            check(miss != null && !miss.fromOpeningBook && miss.column == 0
                    && miss.outcome == Outcome.WIN, "book miss uses real search");
            check(engine.searchWithBook(new int[] {0, 1, 0, 1, 0, 1, 0},
                    8, 40_000, -1) == null, "terminal position");
        }
        System.out.println("JNI book smoke checks passed: " + (expected ? "bundled" : "fallback"));
    }
}
