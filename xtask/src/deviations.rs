pub struct Deviation {
    pub suite: String,
    pub id: String,
    pub profile: String,
    pub reason: String,
    pub issue: Option<String>,
}

pub fn parse_deviations(text: &str) -> Result<Vec<Deviation>, String> {
    let mut deviations = Vec::new();
    let mut current: Option<(String, String, String, String, Option<String>)> = None;

    for (line_num, line) in text.lines().enumerate() {
        let line_num = line_num + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if trimmed == "[[deviation]]" {
            if let Some(c) = current.take() {
                deviations.push(Deviation {
                    suite: c.0,
                    id: c.1,
                    profile: c.2,
                    reason: c.3,
                    issue: c.4,
                });
            }
            current = Some((
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                None,
            ));
            continue;
        }

        if current.is_none() {
            return Err(format!("line {}: key outside deviation entry", line_num));
        }

        let eq_pos = trimmed
            .find('=')
            .ok_or_else(|| format!("line {}: missing '='", line_num))?;
        let key = trimmed[..eq_pos].trim().to_string();
        let rest = trimmed[eq_pos + 1..].trim_start();

        if !rest.starts_with('"') {
            return Err(format!("line {}: expected '\"'", line_num));
        }

        let mut val = String::new();
        let mut chars = rest[1..].chars();
        loop {
            match chars.next() {
                Some('"') => break,
                Some('\\') => match chars.next() {
                    Some('\"') => val.push('"'),
                    Some('\\') => val.push('\\'),
                    Some(c) => return Err(format!("line {}: unknown escape '\\{}'", line_num, c)),
                    None => return Err(format!("line {}: unterminated string", line_num)),
                },
                Some(c) => val.push(c),
                None => return Err(format!("line {}: unterminated string", line_num)),
            }
        }

        if let Some(c) = current.as_mut() {
            match key.as_str() {
                "suite" => c.0 = val,
                "id" => c.1 = val,
                "profile" => c.2 = val,
                "reason" => c.3 = val,
                "issue" => c.4 = Some(val),
                _ => return Err(format!("line {}: unknown key '{}'", line_num, key)),
            }
        } else {
            return Err(format!("line {}: internal error", line_num));
        }
    }

    if let Some(c) = current {
        if c.0.is_empty() || c.1.is_empty() || c.2.is_empty() || c.3.is_empty() {
            return Err("missing required keys (suite, id, profile, reason)".to_string());
        }
        deviations.push(Deviation {
            suite: c.0,
            id: c.1,
            profile: c.2,
            reason: c.3,
            issue: c.4,
        });
    }

    Ok(deviations)
}

pub struct Failure {
    pub suite: String,
    pub id: String,
    pub profile: String,
    pub detail: String,
}

pub fn check_lock(failures: &[Failure], deviations: &[Deviation]) -> Result<(), String> {
    let mut errors = Vec::new();

    for f in failures {
        if !deviations
            .iter()
            .any(|d| d.suite == f.suite && d.profile == f.profile && d.id == f.id)
        {
            errors.push(format!(
                "unlisted failure: {} {} {}",
                f.suite, f.profile, f.id
            ));
            errors.push(f.detail.clone());
        }
    }

    for d in deviations {
        if !failures
            .iter()
            .any(|f| f.suite == d.suite && f.profile == d.profile && f.id == d.id)
        {
            errors.push(format!(
                "deviation {} {} {} now passes: remove it from fixtures/deviations.toml",
                d.suite, d.profile, d.id
            ));
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ok() {
        let text = r#"
[[deviation]]
suite = "G-EXPORT"
id = "cm-0.31/0001"
profile = "default"
reason = "why"
issue = "optional link"

[[deviation]]
suite = "G-STATE"
id = "test"
profile = "default"
reason = "another"
"#;
        let devs = parse_deviations(text).expect("parse should succeed");
        assert_eq!(devs.len(), 2);
        assert_eq!(devs[0].issue, Some("optional link".to_string()));
    }

    #[test]
    fn parse_unknown_key() {
        let text = r#"[[deviation]]
suite = "G-EXPORT"
id = "cm-0.31/0001"
profile = "default"
reason = "why"
unknown = "val"
"#;
        let Err(e) = parse_deviations(text) else {
            panic!("expected error")
        };
        assert!(e.contains("unknown key"));
    }

    #[test]
    fn parse_missing_key() {
        let text = r#"[[deviation]]
suite = "G-EXPORT"
id = "cm-0.31/0001"
profile = "default"
"#;
        let Err(e) = parse_deviations(text) else {
            panic!("expected error")
        };
        assert!(e.contains("missing required keys"));
    }

    #[test]
    fn parse_unterminated_string() {
        let text = r#"[[deviation]]
suite = "G-EXPORT"
id = "cm-0.31/0001"
profile = "default"
reason = "why"
issue = "broken
"#;
        let Err(e) = parse_deviations(text) else {
            panic!("expected error")
        };
        assert!(e.contains("unterminated string"));
    }

    #[test]
    fn check_lock_ok() {
        let failures = vec![Failure {
            suite: "G-EXPORT".into(),
            id: "a".into(),
            profile: "default".into(),
            detail: "diff".into(),
        }];
        let deviations = vec![Deviation {
            suite: "G-EXPORT".into(),
            id: "a".into(),
            profile: "default".into(),
            reason: "r".into(),
            issue: None,
        }];
        assert!(check_lock(&failures, &deviations).is_ok());
    }

    #[test]
    fn check_lock_unlisted_failing() {
        let failures = vec![Failure {
            suite: "G-EXPORT".into(),
            id: "a".into(),
            profile: "default".into(),
            detail: "some diff".into(),
        }];
        let deviations = Vec::<Deviation>::new();
        let Err(e) = check_lock(&failures, &deviations) else {
            panic!("expected error")
        };
        assert!(e.contains("unlisted"));
        assert!(e.contains("some diff"));
    }

    #[test]
    fn check_lock_listed_but_passing() {
        let failures = Vec::<Failure>::new();
        let deviations = vec![Deviation {
            suite: "G-EXPORT".into(),
            id: "a".into(),
            profile: "default".into(),
            reason: "r".into(),
            issue: None,
        }];
        let Err(e) = check_lock(&failures, &deviations) else {
            panic!("expected error")
        };
        assert!(e.contains("remove"));
    }
}
