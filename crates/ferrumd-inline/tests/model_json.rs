#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

mod tests {
    use crate::golden::{golden_ids, load_golden};
    use ferrumd_inline::model::Token;

    #[test]
    fn model_json_goldens_round_trip() {
        let profiles = ["default", "all-extensions", "gitlab-math"];
        let mut total_tokens = 0usize;

        for profile in profiles {
            let ids = golden_ids(profile, "inline.json");
            for id in ids {
                let value: serde_json::Value = load_golden(profile, &id, "inline.json");
                if let Some(entries) = value.as_array() {
                    for entry in entries {
                        let text = entry.get("text").and_then(|v| v.as_str()).unwrap_or("");
                        if let Some(tokens) = entry.get("tokens").and_then(|v| v.as_array()) {
                            for tok_val in tokens {
                                let token =
                                    Token::from_golden_json(tok_val, text).unwrap_or_else(|e| {
                                        panic!("Failed to parse token in {}/{}: {}", profile, id, e)
                                    });
                                let out = token.to_golden_json(text);
                                assert_eq!(
                                    out,
                                    *tok_val,
                                    "Mismatch in {}/{} for token {:?}",
                                    profile,
                                    id,
                                    tok_val.get("type")
                                );
                                total_tokens += 1;
                            }
                        }
                    }
                }
            }
        }

        assert!(
            total_tokens >= 5000,
            "Expected at least 5000 tokens, found {}",
            total_tokens
        );
    }
}
