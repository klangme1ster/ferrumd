#[cfg(feature = "testing")]
mod tests {
    use serde_json::Value;
    use tbd_model::state::{State, TaskListMeta};

    #[test]
    fn golden_states_round_trip() {
        let profiles = ["default", "all-extensions", "gitlab-math"];
        let mut total = 0;
        for profile in profiles {
            let ids = tbd_model::testing::golden_ids(profile, "state.json");
            for id in &ids {
                let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join("fixtures")
                    .join("golden")
                    .join(profile)
                    .join(format!("{}.state.json", id));
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("Failed to read {}: {}", id, e));

                let parsed: Vec<State> = serde_json::from_str(&text)
                    .unwrap_or_else(|e| panic!("Failed to parse {}: {}", id, e));
                let serialized = serde_json::to_value(&parsed)
                    .unwrap_or_else(|e| panic!("Failed to serialize {}: {}", id, e));
                let original: Value = serde_json::from_str(&text)
                    .unwrap_or_else(|e| panic!("Failed to parse original {}: {}", id, e));

                tbd_model::testing::assert_json_eq(&serialized, &original);
                total += 1;
            }
        }
        assert!(
            total >= 4000,
            "Expected at least 4000 documents, found {}",
            total
        );
    }

    #[test]
    fn task_list_meta_ordered_vs_unordered() {
        let unordered_json = r#"{"ordered": false, "marker": "-", "loose": false}"#;
        let ordered_json = r#"{"ordered": true, "start": 1, "delimiter": ".", "loose": false}"#;

        let unordered: TaskListMeta =
            serde_json::from_str(unordered_json).expect("unordered parse");
        let ordered: TaskListMeta = serde_json::from_str(ordered_json).expect("ordered parse");

        assert!(matches!(unordered, TaskListMeta::Unordered(_)));
        assert!(matches!(ordered, TaskListMeta::Ordered(_)));

        // Unordered without ordered key serializes back without it
        let unordered_no_key = r#"{"marker": "-", "loose": false}"#;
        let meta: TaskListMeta =
            serde_json::from_str(unordered_no_key).expect("unordered no key parse");
        let serialized = serde_json::to_value(&meta).expect("serialize");
        assert!(
            !serialized.get("ordered").is_some(),
            "ordered key should be absent"
        );
    }

    #[test]
    fn unknown_name_is_error() {
        let Err(err) = serde_json::from_str::<State>(r#"{"name":"nope"}"#) else {
            panic!("expected an error");
        };
        assert!(
            err.to_string().contains("nope"),
            "Error message should contain 'nope': {}",
            err
        );
    }
}
