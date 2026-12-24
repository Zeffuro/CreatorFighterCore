use sha2::{Digest, Sha256};
use std::{env, fs, path::Path, process::Command};

fn files(path: &Path, hash: &mut Sha256) {
    println!("cargo:rerun-if-changed={}", path.display());
    let mut entries: Vec<_> = fs::read_dir(path)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            files(&path, hash);
        } else {
            println!("cargo:rerun-if-changed={}", path.display());
            hash.update(path.to_string_lossy().replace('\\', "/").as_bytes());
            let bytes = fs::read(&path).unwrap();
            if let Ok(text) = std::str::from_utf8(&bytes) {
                hash.update(text.replace("\r\n", "\n").as_bytes());
            } else {
                hash.update(bytes);
            }
        }
    }
}

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn quoted(value: &str) -> String {
    let mut result = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => result.push_str("\\\\"),
            '\"' => result.push_str("\\\""),
            c if c.is_control() => result.push_str(&format!("\\u{:04x}", c as u32)),
            c => result.push(c),
        }
    }
    result.push('\"');
    result
}

fn main() {
    for key in ["CF_SOURCE_COMMIT", "CF_SOURCE_REF", "CF_SOURCE_DIRTY"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    // Git state can change without changing the functional source hash.
    if let Some(directory) = git(&["rev-parse", "--git-dir"]) {
        println!("cargo:rerun-if-changed={directory}");
    }

    let mut rules = Sha256::new();
    files(Path::new("src/combat"), &mut rules);
    rules.update(
        fs::read_to_string("src/replay.rs")
            .unwrap()
            .replace("\r\n", "\n"),
    );
    println!("cargo:rerun-if-changed=src/replay.rs");
    let rules_hash = format!("{:x}", rules.finalize());
    println!("cargo:rustc-env=CF_RULES_HASH={rules_hash}");
    let mut build = Sha256::new();
    for directory in [
        "src",
        "examples",
        "tests",
        "data",
        "web",
        "lobby/connect/src",
        "lobby/protocol/src",
    ] {
        files(Path::new(directory), &mut build);
    }
    for file in ["build.rs", "Cargo.toml", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={file}");
        let bytes = fs::read(file).unwrap();
        if let Ok(text) = std::str::from_utf8(&bytes) {
            build.update(text.replace("\r\n", "\n"));
        } else {
            build.update(bytes);
        }
    }
    let source_hash = format!("{:x}", build.finalize());
    println!("cargo:rustc-env=CF_BUILD_HASH={source_hash}");
    let commit = env::var("CF_SOURCE_COMMIT")
        .ok()
        .or_else(|| git(&["rev-parse", "HEAD"]))
        .unwrap_or_else(|| "unknown".into());
    let source_ref = env::var("CF_SOURCE_REF")
        .ok()
        .or_else(|| git(&["rev-parse", "--abbrev-ref", "HEAD"]))
        .unwrap_or_else(|| "unknown".into());
    let dirty = env::var("CF_SOURCE_DIRTY")
        .map(|v| v == "true")
        .unwrap_or_else(|_| {
            git(&["status", "--porcelain", "--untracked-files=normal"])
                .is_some_and(|status| !status.is_empty())
        });
    let json = format!(
        "{{\"version\":{},\"source_hash\":{},\"rules_hash\":{},\"commit\":{},\"ref\":{},\"dirty\":{dirty}}}",
        quoted(&env::var("CARGO_PKG_VERSION").unwrap()), quoted(&source_hash),
        quoted(&rules_hash), quoted(&commit), quoted(&source_ref),
    );
    println!("cargo:rustc-env=CF_BUILD_INFO={json}");
}
