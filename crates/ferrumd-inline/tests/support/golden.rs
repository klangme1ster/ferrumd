use std::fmt::Write;
use std::fs;
use std::path::Path;

pub fn golden_ids(profile: &str, kind: &str) -> Vec<String> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures")
        .join("golden")
        .join(profile);
    let mut ids = Vec::new();
    collect_ids(&base, "", kind, &mut ids);
    ids.sort();
    ids
}

fn collect_ids(dir: &Path, prefix: &str, kind: &str, out: &mut Vec<String>) {
    if !dir.exists() {
        return;
    }
    let entries = fs::read_dir(dir).expect("read dir");
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let file_name = path
                .file_name()
                .expect("expected file name")
                .to_string_lossy();
            let new_prefix = if prefix.is_empty() {
                file_name.into_owned()
            } else {
                format!("{}/{}", prefix, file_name)
            };
            collect_ids(&path, &new_prefix, kind, out);
        } else if path.to_string_lossy().ends_with(&format!(".{}", kind)) {
            let file_name = path
                .file_name()
                .expect("expected file name")
                .to_string_lossy();
            let stem = file_name
                .strip_suffix(&format!(".{}", kind))
                .expect("expected suffix");
            let id = if prefix.is_empty() {
                stem.to_owned()
            } else {
                format!("{}/{}", prefix, stem)
            };
            out.push(id);
        }
    }
}

pub fn load_golden<T: serde::de::DeserializeOwned>(profile: &str, id: &str, kind: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures")
        .join("golden")
        .join(profile)
        .join(format!("{}.{}", id, kind));
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("Failed to read {}: {}", path.display(), e));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("Failed to parse {}: {}", path.display(), e))
}

pub fn assert_json_eq(a: &serde_json::Value, b: &serde_json::Value) {
    if a == b {
        return;
    }
    let a_pretty = serde_json::to_string_pretty(a).expect("failed to serialize a");
    let b_pretty = serde_json::to_string_pretty(b).expect("failed to serialize b");
    let diff = similar::TextDiff::from_lines(&a_pretty, &b_pretty);
    let mut output = String::new();
    for change in diff.iter_all_changes() {
        let sign = match change.tag() {
            similar::ChangeTag::Delete => "-",
            similar::ChangeTag::Insert => "+",
            similar::ChangeTag::Equal => " ",
        };
        let _ = write!(output, "{}{}", sign, change);
    }
    panic!("JSON mismatch:\n{}", output);
}
