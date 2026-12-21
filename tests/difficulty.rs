use renzy_connect_four::Difficulty;

#[test]
fn session_presets_match_standalone_limits() {
    for level in Difficulty::ALL {
        let plain = level.limits();
        let session = level.engine_limits();
        assert_eq!(session.max_depth, plain.max_depth);
        assert_eq!(session.node_budget, plain.node_budget);
        assert_eq!(session.time_limit, None);
        assert_eq!(
            session.endgame_empty_cells,
            if matches!(level, Difficulty::Expert | Difficulty::Master) {
                14
            } else {
                0
            }
        );
    }
}

#[test]
fn presets_increase_search_resources() {
    for pair in Difficulty::ALL.windows(2) {
        let lower = pair[0].limits();
        let higher = pair[1].limits();
        assert!(higher.max_depth > lower.max_depth);
        assert!(higher.node_budget > lower.node_budget);
        assert!(higher.cache_entries >= lower.cache_entries);
    }
}
