//! Whisper model catalog (ggml files from Hugging Face) and local model storage.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelId {
    Base,
    Small,
    LargeV3Turbo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSpec {
    pub id: ModelId,
    pub file_name: &'static str,
    pub size_bytes: u64,
    #[serde(skip)]
    pub sha256: &'static str,
}

pub const DEFAULT_MODEL: ModelId = ModelId::Small;

pub const CATALOG: [ModelSpec; 3] = [
    ModelSpec {
        id: ModelId::Base,
        file_name: "ggml-base.bin",
        size_bytes: 147_951_465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    },
    ModelSpec {
        id: ModelId::Small,
        file_name: "ggml-small.bin",
        size_bytes: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
    ModelSpec {
        id: ModelId::LargeV3Turbo,
        file_name: "ggml-large-v3-turbo.bin",
        size_bytes: 1_624_555_275,
        sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
    },
];

impl ModelId {
    pub fn spec(self) -> &'static ModelSpec {
        CATALOG.iter().find(|m| m.id == self).expect("every model is in the catalog")
    }

    pub fn name(self) -> &'static str {
        match self {
            ModelId::Base => "base",
            ModelId::Small => "small",
            ModelId::LargeV3Turbo => "large-v3-turbo",
        }
    }
}

/// Default download location.
pub fn hf_url(base: &str, spec: &ModelSpec) -> String {
    format!("{}/ggerganov/whisper.cpp/resolve/main/{}", base.trim_end_matches('/'), spec.file_name)
}

pub fn model_path(models_dir: &Path, id: ModelId) -> PathBuf {
    models_dir.join(id.spec().file_name)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub id: ModelId,
    pub size_bytes: u64,
    pub installed: bool,
}

/// A model counts as installed when the file exists with the expected size (the hash was
/// verified at download time; re-hashing 1.6 GB at every start would be too slow).
pub fn statuses(models_dir: &Path) -> Vec<ModelStatus> {
    CATALOG
        .iter()
        .map(|m| ModelStatus {
            id: m.id,
            size_bytes: m.size_bytes,
            installed: std::fs::metadata(models_dir.join(m.file_name)).is_ok_and(|md| md.len() == m.size_bytes),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        for m in &CATALOG {
            assert_eq!(m.sha256.len(), 64);
            assert!(m.file_name.starts_with("ggml-") && m.file_name.ends_with(".bin"));
            assert_eq!(m.id.spec(), m);
        }
        assert_eq!(DEFAULT_MODEL, ModelId::Small);
    }

    #[test]
    fn urls_and_paths() {
        assert_eq!(
            hf_url("https://huggingface.co/", ModelId::Small.spec()),
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin"
        );
        assert!(model_path(Path::new("models"), ModelId::Base).ends_with("ggml-base.bin"));
    }

    #[test]
    fn installed_only_with_the_right_size() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("ggml-base.bin"), b"truncated").unwrap();
        let s = statuses(dir.path());
        assert!(s.iter().all(|m| !m.installed));
    }

    #[test]
    fn ids_serialize_as_kebab_case() {
        assert_eq!(serde_json::to_string(&ModelId::LargeV3Turbo).unwrap(), "\"large-v3-turbo\"");
        assert_eq!(serde_json::from_str::<ModelId>("\"small\"").unwrap(), ModelId::Small);
    }
}
