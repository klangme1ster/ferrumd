use std::process::Command;

pub struct Lock {
    pub repo: String,
    pub sha: String,
    pub date: String,
}

pub fn parse_lock(content: &str) -> Result<Lock, String> {
    let mut repo = None;
    let mut sha = None;
    let mut date = None;

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            let value = value.trim().trim_matches('"');
            match key {
                "repo" => repo = Some(value.to_string()),
                "sha" => sha = Some(value.to_string()),
                "date" => date = Some(value.to_string()),
                _ => {}
            }
        }
    }

    let repo = repo.ok_or_else(|| "Missing 'repo' in upstream/UPSTREAM.lock".to_string())?;
    let sha = sha.ok_or_else(|| "Missing 'sha' in upstream/UPSTREAM.lock".to_string())?;
    let date = date.ok_or_else(|| "Missing 'date' in upstream/UPSTREAM.lock".to_string())?;

    Ok(Lock { repo, sha, date })
}

pub fn verify_upstream() -> Result<Lock, String> {
    let lock_path = "upstream/UPSTREAM.lock";
    let content = std::fs::read_to_string(lock_path)
        .map_err(|e| format!("Failed to read {}: {}", lock_path, e))?;
    let lock = parse_lock(&content)?;

    let output = Command::new("git")
        .args(["-C", "upstream/marktext", "rev-parse", "HEAD"])
        .output()
        .map_err(|e| format!("Failed to run git command: {}", e))?;

    if !output.status.success() {
        return Err(
            "Submodule not initialized or git command failed. Run `git submodule update --init`."
                .to_string(),
        );
    }

    let current_sha = String::from_utf8_lossy(&output.stdout).trim().to_string();

    if current_sha != lock.sha {
        return Err(format!(
            "SHA mismatch: expected {}, got {}",
            lock.sha, current_sha
        ));
    }

    Ok(lock)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_lock_missing_sha() {
        let content = r#"repo = "https://github.com/marktext/marktext"
date = "2026-11-06""#;
        assert!(parse_lock(content).is_err());
    }
}
