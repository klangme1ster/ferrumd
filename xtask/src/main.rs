#[allow(dead_code)] // shared with tbd-markdown tests via #[path]
mod deviations;
mod golden;
mod report;
mod upstream;

use serde_json::Value;
use std::collections::HashMap;
use std::process::Command;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!(
            "Usage: xtask check-deps | check-wasm | upstream verify | build-wasm | golden refresh|check | report"
        );
        std::process::exit(1);
    }

    match args[0].as_str() {
        "check-deps" => check_deps(),
        "check-wasm" => check_wasm(),
        "upstream" => {
            if args.len() < 2 || args[1] != "verify" {
                eprintln!("Usage: xtask upstream verify");
                std::process::exit(1);
            }
            match upstream::verify_upstream() {
                Ok(lock) => println!("upstream OK: {} @ {} ({})", lock.repo, lock.sha, lock.date),
                Err(e) => {
                    eprintln!("{}", e);
                    std::process::exit(1);
                }
            }
        }
        "golden" => {
            let result = match args.get(1).map(String::as_str) {
                Some("refresh") => golden::refresh(),
                Some("check") => golden::check(),
                _ => Err("Usage: xtask golden refresh | check".to_string()),
            };
            if let Err(e) = result {
                eprintln!("{}", e);
                std::process::exit(1);
            }
        }
        "report" => {
            if let Err(e) = report::report() {
                eprintln!("{}", e);
                std::process::exit(1);
            }
        }
        "build-wasm" => {
            if let Err(e) = build_wasm() {
                eprintln!("{}", e);
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("Unknown command: {}", args[0]);
            std::process::exit(1);
        }
    }
}

fn validate_deps(metadata_json: &str) -> Result<(), String> {
    let meta: Value =
        serde_json::from_str(metadata_json).map_err(|e| format!("Invalid JSON: {}", e))?;
    let packages = meta["packages"].as_array().ok_or("Missing packages")?;

    let mut name_to_idx: HashMap<String, usize> = HashMap::new();

    // First pass: fill name_to_idx
    for (i, pkg) in packages.iter().enumerate() {
        if let Some(name) = pkg["name"].as_str() {
            name_to_idx.insert(name.to_string(), i);
        }
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); packages.len()];

    // Second pass: build adj
    for (i, pkg) in packages.iter().enumerate() {
        if let Some(deps) = pkg["dependencies"].as_array() {
            for dep in deps {
                let dep_name = dep["name"].as_str().unwrap_or("");
                if let Some(&dep_idx) = name_to_idx.get(dep_name) {
                    adj[i].push(dep_idx);
                }
            }
        }
    }

    let targets = [
        "tbd-model",
        "tbd-inline",
        "tbd-markdown",
        "tbd-editor",
        "tbd-core-wasm",
    ];
    let forbidden_patterns = vec!["tauri*", "wry", "tbd-workspace", "tbd-platform"];

    for target in &targets {
        if let Some(&start_idx) = name_to_idx.get(*target) {
            let mut visited = vec![false; packages.len()];
            let mut stack = vec![start_idx];
            while let Some(idx) = stack.pop() {
                if visited[idx] {
                    continue;
                }
                visited[idx] = true;
                let pkg_name = packages[idx]["name"].as_str().unwrap_or("");

                for pattern in &forbidden_patterns {
                    let is_match = if let Some(prefix) = pattern.strip_suffix('*') {
                        pkg_name.starts_with(prefix)
                    } else {
                        pkg_name == *pattern
                    };
                    if is_match {
                        return Err(format!(
                            "ERROR: {} transitively depends on {}",
                            target, pkg_name
                        ));
                    }
                }

                if let Some(deps) = packages[idx]["dependencies"].as_array() {
                    for dep in deps {
                        let dep_name = dep["name"].as_str().unwrap_or("");

                        // Check dependency name against forbidden patterns
                        for pattern in &forbidden_patterns {
                            let is_match = if let Some(prefix) = pattern.strip_suffix('*') {
                                dep_name.starts_with(prefix)
                            } else {
                                dep_name == *pattern
                            };
                            if is_match {
                                return Err(format!(
                                    "ERROR: {} transitively depends on {}",
                                    target, dep_name
                                ));
                            }
                        }

                        if let Some(&dep_idx) = name_to_idx.get(dep_name) {
                            stack.push(dep_idx);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn check_deps() {
    let output = Command::new("cargo")
        .args(["metadata", "--format-version=1"])
        .output()
        .expect("Failed to run cargo metadata");

    if !output.status.success() {
        eprintln!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        std::process::exit(1);
    }

    if let Err(e) = validate_deps(&String::from_utf8_lossy(&output.stdout)) {
        eprintln!("{}", e);
        std::process::exit(1);
    }
}

fn check_wasm() {
    let crates = [
        "tbd-model",
        "tbd-inline",
        "tbd-markdown",
        "tbd-editor",
        "tbd-core-wasm",
    ];
    let mut cmd = Command::new("cargo");
    cmd.args(["build", "--target", "wasm32-unknown-unknown"]);
    for c in &crates {
        cmd.args(["-p", c]);
    }

    let status = cmd.status().expect("Failed to run cargo build");
    if !status.success() {
        std::process::exit(1);
    }
}

fn build_wasm() -> Result<(), String> {
    const OUT_DIR: &str = "web/packages/editor/pkg";
    const WASM_FILE: &str = "target/wasm32-unknown-unknown/release/tbd_core_wasm.wasm";

    // Always run from the repository root, independent of the caller's working directory
    // (the Tauri CLI starts `beforeBuildCommand` in an unrelated directory).
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or_else(|| "Cannot determine the repository root".to_string())?;

    let status = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "tbd-core-wasm",
        ])
        .current_dir(root)
        .status()
        .map_err(|e| format!("Failed to run cargo build: {}", e))?;
    if !status.success() {
        return Err("Step 1 failed: cargo build for tbd-core-wasm".to_string());
    }

    std::fs::create_dir_all(OUT_DIR).map_err(|e| format!("Failed to create {}: {}", OUT_DIR, e))?;

    let status = Command::new("wasm-bindgen")
        .args(["--target", "web", "--out-dir", OUT_DIR, WASM_FILE])
        .current_dir(root)
        .status()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "wasm-bindgen CLI not found. Install the version from Cargo.lock: \
                 cargo install wasm-bindgen-cli --version <x.y.z> --locked"
                    .to_string()
            } else {
                format!("Failed to run wasm-bindgen: {}", e)
            }
        })?;
    if !status.success() {
        return Err("Step 2 failed: wasm-bindgen".to_string());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_deps_forbidden_dependency() {
        let json = include_str!("../tests/fixtures/deps_forbidden.json");
        let result = validate_deps(json);
        assert!(result.is_err());
        let Err(err_msg) = result else {
            panic!("expected an error")
        };
        assert!(err_msg.contains("tbd-model"));
        assert!(err_msg.contains("wry"));
    }

    #[test]
    fn test_check_deps_allows_app_to_depend_on_tauri() {
        let json = r#"{"packages": [
            {"name": "tbd-app", "dependencies": [{"name": "tauri"}, {"name": "tbd-model"}]},
            {"name": "tauri", "dependencies": [{"name": "wry"}]},
            {"name": "wry", "dependencies": []},
            {"name": "tbd-model", "dependencies": []}
        ]}"#;
        assert!(validate_deps(json).is_ok());
    }

    #[test]
    fn test_check_deps_rejects_core_crate_depending_on_app_stack() {
        let json = r#"{"packages": [
            {"name": "tbd-editor", "dependencies": [{"name": "tbd-model"}]},
            {"name": "tbd-model", "dependencies": [{"name": "tauri-runtime"}]},
            {"name": "tauri-runtime", "dependencies": []}
        ]}"#;
        let Err(err) = validate_deps(json) else {
            panic!("expected an error");
        };
        // tbd-model is itself a checked core crate and is reported first.
        assert!(err.contains("tbd-model"));
        assert!(err.contains("tauri-runtime"));
    }
}
