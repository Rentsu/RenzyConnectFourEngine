import com.renzy.connectfour.RenzyConnectFourEngine;
import com.renzy.connectfour.RenzyConnectFourEngine.SearchResult;

public final class JniLifecycleSmoke {
    private static void check(boolean condition, String message) {
        if (!condition) {
            throw new AssertionError(message);
        }
    }

    public static void main(String[] args) {
        int[] winning = {0, 1, 0, 1, 0, 2};
        int[] invalid = {0, 0, 0, 0, 0, 0, 0};

        // Simulate repeatedly entering and leaving a game screen.
        try (RenzyConnectFourEngine persistent = new RenzyConnectFourEngine()) {
            for (int i = 0; i < 64; i++) {
                RenzyConnectFourEngine screen = new RenzyConnectFourEngine(1024);
                try {
                    check(screen.search(invalid, 8, 128, 100, 0) == null,
                            "invalid history rejected");
                    SearchResult result = screen.search(winning, 8, 128, 100, 0);
                    check(result != null && result.column == 0, "legal forced move");
                    screen.clearCache();
                    check(screen.search(new int[0], 8, 0, -1, 0).completedDepth == 0,
                            "zero-budget fallback");
                } finally {
                    screen.close();
                    screen.close();
                }
                try {
                    screen.clearCache();
                    throw new AssertionError("closed engine accepted cache clear");
                } catch (IllegalStateException expected) {
                    // Closed native handle is inaccessible.
                }
                SearchResult result = persistent.search(winning, 8, 128, -1, 0);
                check(result != null && result.column == 0, "independent live session");
            }
        }
        System.out.println("JNI lifecycle smoke checks passed (64 sessions)");
    }
}
