use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Debug, Deserialize)]
pub struct BuildInfo {
    pub version: &'static str,
    pub source_hash: &'static str,
    pub rules_hash: &'static str,
    pub commit: &'static str,
    #[serde(rename = "ref")]
    pub ref_name: &'static str,
    pub dirty: bool,
}

pub fn current() -> &'static BuildInfo {
    static INFO: OnceLock<BuildInfo> = OnceLock::new();
    // Packaging reads this same record from the executable, never a separate stamp.
    const RECORD: &str = concat!(
        "CF_BUILD_INFO_BEGIN",
        env!("CF_BUILD_INFO"),
        "CF_BUILD_INFO_END"
    );
    INFO.get_or_init(|| {
        let json = std::hint::black_box(RECORD)
            .strip_prefix("CF_BUILD_INFO_BEGIN")
            .unwrap()
            .strip_suffix("CF_BUILD_INFO_END")
            .unwrap();
        serde_json::from_str(json).expect("valid compile-time build metadata")
    })
}

impl BuildInfo {
    pub fn label(&self) -> String {
        format!(
            "v{} · {}{}",
            self.version,
            &self.source_hash[..8],
            if self.dirty { "*" } else { "" }
        )
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "version": self.version, "renderer_version": self.version,
            "source_hash": self.source_hash, "rules_hash": self.rules_hash,
            "commit": self.commit, "ref": self.ref_name, "dirty": self.dirty,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_metadata_matches_functional_constants() {
        let info = current();
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.source_hash, env!("CF_BUILD_HASH"));
        assert_eq!(info.rules_hash, env!("CF_RULES_HASH"));
        assert_eq!(info.source_hash.len(), 64);
        assert_eq!(info.rules_hash.len(), 64);
        assert!(info.label().starts_with(&format!("v{} · ", info.version)));
        assert_eq!(info.json()["renderer_version"], info.version);
    }
}
