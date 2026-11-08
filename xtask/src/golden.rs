//! `xtask golden refresh|check`: generate and verify golden fixtures from the pinned upstream.

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const GOLDEN_DIR: &str = "fixtures/golden";
const CORPUS_DIR: &str = "fixtures/corpus";
const TOOLS_DIR: &str = "tools/golden";
const UPSTREAM_DIR: &str = "upstream/marktext";
const PROFILES: [&str; 3] = ["default", "all-extensions", "gitlab-math"];
const GOLDEN_SUFFIXES: [&str; 3] = [".state.json", ".export.md", ".inline.json"];
/// CommonMark 0.31.2 ships 652 examples, GFM 0.29 ships 672.
const MIN_CM_EXAMPLES: usize = 652;
const MIN_GFM_EXAMPLES: usize = 672;

/// Temporary directory that is removed on drop, also when a step fails.
struct TempDir(PathBuf);

impl TempDir {
    fn create() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!("tbd-golden-{}", std::process::id()));
        if path.exists() {
            std::fs::remove_dir_all(&path)
                .map_err(|e| format!("Failed to clean {}: {}", path.display(), e))?;
        }
        std::fs::create_dir_all(&path)
            .map_err(|e| format!("Failed to create {}: {}", path.display(), e))?;
        Ok(Self(path))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("Failed to create {}: {}", to.display(), e))?;
    let entries =
        std::fs::read_dir(from).map_err(|e| format!("Failed to read {}: {}", from.display(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Failed to read entry: {}", e))?;
        let target = to.join(entry.file_name());
        let file_type = entry
            .file_type()
            .map_err(|e| format!("Failed to stat {}: {}", entry.path().display(), e))?;
        if file_type.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)
                .map_err(|e| format!("Failed to copy {}: {}", entry.path().display(), e))?;
        }
    }
    Ok(())
}

fn run(cmd: &mut Command, what: &str) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("Failed to start {}: {}", what, e))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Step failed: {}", what))
    }
}

/// Exports the pinned upstream commit into `dest` without touching the submodule.
fn export_upstream(dest: &Path) -> Result<(), String> {
    let mut archive = Command::new("git")
        .args(["-C", UPSTREAM_DIR, "archive", "HEAD"])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to start git archive: {}", e))?;
    let stdout = archive
        .stdout
        .take()
        .ok_or_else(|| "git archive produced no stdout".to_string())?;
    let tar_status = Command::new("tar")
        .arg("-x")
        .arg("-C")
        .arg(dest)
        .stdin(Stdio::from(stdout))
        .status()
        .map_err(|e| format!("Failed to start tar: {}", e))?;
    let archive_status = archive
        .wait()
        .map_err(|e| format!("git archive failed: {}", e))?;
    if archive_status.success() && tar_status.success() {
        Ok(())
    } else {
        Err("Failed to export the pinned upstream commit".to_string())
    }
}

pub fn refresh() -> Result<(), String> {
    let lock = crate::upstream::verify_upstream()?;
    println!("golden refresh: upstream {}", lock.sha);

    let tmp = TempDir::create()?;
    let checkout = tmp.0.join("checkout");
    let out = tmp.0.join("out");
    let corpus = tmp.0.join("corpus");
    std::fs::create_dir_all(&checkout)
        .map_err(|e| format!("Failed to create checkout dir: {}", e))?;
    std::fs::create_dir_all(&out).map_err(|e| format!("Failed to create out dir: {}", e))?;

    export_upstream(&checkout)?;
    copy_dir(Path::new(CORPUS_DIR), &corpus)?;
    copy_dir(
        Path::new(TOOLS_DIR),
        &checkout.join("packages/muya/test/golden"),
    )?;

    run(
        Command::new("pnpm")
            .args([
                "install",
                "--frozen-lockfile",
                "--ignore-scripts",
                "--filter",
                "@muyajs/core...",
            ])
            .current_dir(&checkout)
            .env("ELECTRON_SKIP_BINARY_DOWNLOAD", "1")
            .env("CI", "true"),
        "pnpm install in the upstream checkout",
    )?;

    run(
        Command::new("pnpm")
            .args([
                "-C",
                "packages/muya",
                "exec",
                "vitest",
                "run",
                "--config",
                "test/golden/golden.config.ts",
            ])
            .current_dir(&checkout)
            .env("GOLDEN_OUT", &out)
            .env("GOLDEN_CORPUS", &corpus),
        "vitest golden export",
    )?;

    if Path::new(GOLDEN_DIR).exists() {
        std::fs::remove_dir_all(GOLDEN_DIR)
            .map_err(|e| format!("Failed to clean {}: {}", GOLDEN_DIR, e))?;
    }
    copy_dir(&out, Path::new(GOLDEN_DIR))?;
    println!("golden refresh: done");
    Ok(())
}

fn collect_files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("Failed to read {}: {}", dir.display(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Failed to read entry: {}", e))?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, ext, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            out.push(path);
        }
    }
    Ok(())
}

fn contains_key(value: &Value, key: &str) -> bool {
    match value {
        Value::Object(map) => map.contains_key(key) || map.values().any(|v| contains_key(v, key)),
        Value::Array(items) => items.iter().any(|v| contains_key(v, key)),
        _ => false,
    }
}

/// Verifies a golden tree without running Node. Returns a one-line summary.
fn check_in(golden: &Path, corpus: &Path, min_cm: usize, min_gfm: usize) -> Result<String, String> {
    let manifest_path = golden.join("manifest.json");
    let text = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Failed to read {}: {}", manifest_path.display(), e))?;
    let manifest: Value =
        serde_json::from_str(&text).map_err(|e| format!("Invalid manifest.json: {}", e))?;

    let mut corpus_files = Vec::new();
    if corpus.exists() {
        collect_files(corpus, "md", &mut corpus_files)?;
    }
    let corpus_ids: BTreeSet<String> = corpus_files
        .iter()
        .filter_map(|p| p.strip_prefix(corpus).ok())
        .map(|p| {
            let rel = p.to_string_lossy().replace('\\', "/");
            format!("corpus/{}", rel.trim_end_matches(".md"))
        })
        .collect();

    let mut documents = 0;
    for profile in PROFILES {
        let ids: BTreeSet<&str> = manifest
            .get(profile)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("manifest.json has no profile '{}'", profile))?
            .iter()
            .filter_map(Value::as_str)
            .collect();

        let cm = ids.iter().filter(|i| i.starts_with("cm-0.31/")).count();
        let gfm = ids.iter().filter(|i| i.starts_with("gfm-0.29/")).count();
        if cm < min_cm || gfm < min_gfm {
            return Err(format!(
                "Profile '{}': expected at least {} CommonMark and {} GFM examples, found {} and {}",
                profile, min_cm, min_gfm, cm, gfm
            ));
        }
        for id in &corpus_ids {
            if !ids.contains(id.as_str()) {
                return Err(format!(
                    "Profile '{}': corpus document '{}' has no golden",
                    profile, id
                ));
            }
        }
        for id in &ids {
            for suffix in GOLDEN_SUFFIXES {
                let file = golden.join(profile).join(format!("{}{}", id, suffix));
                if !file.is_file() {
                    return Err(format!("Missing golden file {}", file.display()));
                }
            }
        }
        documents = ids.len();
    }

    let mut json_files = Vec::new();
    collect_files(golden, "json", &mut json_files)?;
    for file in &json_files {
        let content = std::fs::read_to_string(file)
            .map_err(|e| format!("Failed to read {}: {}", file.display(), e))?;
        let value: Value = serde_json::from_str(&content)
            .map_err(|e| format!("Invalid JSON in {}: {}", file.display(), e))?;
        if contains_key(&value, "parent") {
            return Err(format!("{} contains the key 'parent'", file.display()));
        }
    }

    Ok(format!(
        "golden check OK: {} profiles x {} documents, {} JSON files without 'parent'",
        PROFILES.len(),
        documents,
        json_files.len()
    ))
}

pub fn check() -> Result<(), String> {
    let summary = check_in(
        Path::new(GOLDEN_DIR),
        Path::new(CORPUS_DIR),
        MIN_CM_EXAMPLES,
        MIN_GFM_EXAMPLES,
    )?;
    println!("{}", summary);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_tree(name: &str, with_parent: bool, drop_file: bool) -> (TempDir, PathBuf, PathBuf) {
        let tmp = TempDir(std::env::temp_dir().join(format!(
            "tbd-golden-test-{}-{}",
            std::process::id(),
            name
        )));
        let _ = fs::remove_dir_all(&tmp.0);
        let golden = tmp.0.join("golden");
        let corpus = tmp.0.join("corpus");
        fs::create_dir_all(&corpus).expect("corpus dir");
        fs::write(corpus.join("a.md"), "# a\n").expect("corpus file");

        let ids = ["cm-0.31/0001", "gfm-0.29/0001", "corpus/a"];
        let mut manifest = serde_json::Map::new();
        for profile in PROFILES {
            manifest.insert(profile.to_string(), serde_json::json!(ids));
            for id in ids {
                for suffix in GOLDEN_SUFFIXES {
                    let file = golden.join(profile).join(format!("{}{}", id, suffix));
                    fs::create_dir_all(file.parent().expect("parent dir")).expect("dir");
                    let body = if suffix.ends_with("json") {
                        if with_parent {
                            "{\"a\":[{\"parent\":1}]}".to_string()
                        } else {
                            "{\"a\":[]}".to_string()
                        }
                    } else {
                        "x\n".to_string()
                    };
                    fs::write(&file, body).expect("write golden");
                }
            }
        }
        if drop_file {
            fs::remove_file(golden.join("default/corpus/a.export.md")).expect("remove");
        }
        fs::write(
            golden.join("manifest.json"),
            serde_json::to_string(&Value::Object(manifest)).expect("manifest"),
        )
        .expect("write manifest");
        (tmp, golden, corpus)
    }

    #[test]
    fn check_accepts_complete_tree() {
        let (_tmp, golden, corpus) = make_tree("ok", false, false);
        assert!(check_in(&golden, &corpus, 1, 1).is_ok());
    }

    #[test]
    fn check_rejects_missing_file() {
        let (_tmp, golden, corpus) = make_tree("missing", false, true);
        let err = check_in(&golden, &corpus, 1, 1).expect_err("must fail");
        assert!(err.contains("Missing golden file"));
    }

    #[test]
    fn check_rejects_parent_key() {
        let (_tmp, golden, corpus) = make_tree("parent", true, false);
        let err = check_in(&golden, &corpus, 1, 1).expect_err("must fail");
        assert!(err.contains("'parent'"));
    }

    #[test]
    fn check_rejects_too_few_examples() {
        let (_tmp, golden, corpus) = make_tree("few", false, false);
        assert!(check_in(&golden, &corpus, 2, 1).is_err());
    }
}
