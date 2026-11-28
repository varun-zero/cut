use crate::AiError;
use cut_media::sha256_hex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// On-demand local AI model families managed by `ModelCache` (downloaded separately to keep binary small).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum AiModelKind {
    WhisperBase,
    RmbgMatte,
    RealEsrgan,
    RifeInterp,
    DemucsStems,
    VoiceIsolation,
    SubjectDetector,
}

/// Static catalog descriptor for a downloadable local ONNX/GGML model artifact.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct ModelSpec {
    pub id: String,
    pub kind: AiModelKind,
    pub filename: String,
    pub expected_sha256: String,
    pub approx_size_mb: u32,
    pub license: String,
    pub runtime_format: String,
}

/// Installation and integrity verification state for a single model in `ModelCache`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct ModelStatus {
    pub spec: ModelSpec,
    pub installed: bool,
    pub verified: bool,
    pub local_path: String,
    pub bytes_on_disk: u64,
    pub actual_sha256: Option<String>,
}

/// Returns the built-in catalog of supported local AI models (not bundled in the `cut` binary).
#[must_use]
pub fn builtin_model_catalog() -> Vec<ModelSpec> {
    vec![
        ModelSpec {
            id: "whisper-base-en".to_string(),
            kind: AiModelKind::WhisperBase,
            filename: "whisper-base-en.onnx".to_string(),
            expected_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                .to_string(),
            approx_size_mb: 142,
            license: "MIT".to_string(),
            runtime_format: "onnx".to_string(),
        },
        ModelSpec {
            id: "rmbg-1.4-fp16".to_string(),
            kind: AiModelKind::RmbgMatte,
            filename: "rmbg-1.4-fp16.onnx".to_string(),
            expected_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                .to_string(),
            approx_size_mb: 88,
            license: "Apache-2.0".to_string(),
            runtime_format: "onnx".to_string(),
        },
        ModelSpec {
            id: "realesrgan-x2-plus".to_string(),
            kind: AiModelKind::RealEsrgan,
            filename: "realesrgan-x2-plus.onnx".to_string(),
            expected_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                .to_string(),
            approx_size_mb: 64,
            license: "BSD-3-Clause".to_string(),
            runtime_format: "onnx".to_string(),
        },
        ModelSpec {
            id: "rife-v4.15-lite".to_string(),
            kind: AiModelKind::RifeInterp,
            filename: "rife-v4.15-lite.onnx".to_string(),
            expected_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                .to_string(),
            approx_size_mb: 24,
            license: "MIT".to_string(),
            runtime_format: "onnx".to_string(),
        },
        ModelSpec {
            id: "htdemucs-4stems".to_string(),
            kind: AiModelKind::DemucsStems,
            filename: "htdemucs-4stems.onnx".to_string(),
            expected_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                .to_string(),
            approx_size_mb: 168,
            license: "MIT".to_string(),
            runtime_format: "onnx".to_string(),
        },
        ModelSpec {
            id: "voice-iso-clean".to_string(),
            kind: AiModelKind::VoiceIsolation,
            filename: "voice-iso-clean.onnx".to_string(),
            expected_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                .to_string(),
            approx_size_mb: 19,
            license: "Apache-2.0".to_string(),
            runtime_format: "onnx".to_string(),
        },
        ModelSpec {
            id: "subject-saliency-v1".to_string(),
            kind: AiModelKind::SubjectDetector,
            filename: "subject-saliency-v1.onnx".to_string(),
            expected_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                .to_string(),
            approx_size_mb: 14,
            license: "Apache-2.0".to_string(),
            runtime_format: "onnx".to_string(),
        },
    ]
}

/// Local on-demand model cache with strict filename confinement and SHA-256 checksum verification.
#[derive(Debug, Clone)]
pub struct ModelCache {
    root_dir: PathBuf,
    catalog: Vec<ModelSpec>,
}

impl ModelCache {
    #[must_use]
    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
            catalog: builtin_model_catalog(),
        }
    }

    #[must_use]
    pub fn with_catalog(root_dir: impl Into<PathBuf>, catalog: Vec<ModelSpec>) -> Self {
        Self {
            root_dir: root_dir.into(),
            catalog,
        }
    }

    #[must_use]
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn spec_by_id(&self, model_id: &str) -> Result<&ModelSpec, AiError> {
        self.catalog
            .iter()
            .find(|m| m.id == model_id)
            .ok_or_else(|| AiError::ModelNotFound(model_id.to_string()))
    }

    pub fn model_path(&self, model_id: &str) -> Result<PathBuf, AiError> {
        let spec = self.spec_by_id(model_id)?;
        validate_safe_filename(&spec.filename)?;
        Ok(self.root_dir.join(&spec.filename))
    }

    /// Installs a model from a local file into the cache and verifies its SHA-256 checksum
    /// against `expected_sha256` (or the catalog checksum if `expected_sha256` is `None`).
    pub fn register_local_file(
        &self,
        model_id: &str,
        source_path: &Path,
        expected_sha256: Option<&str>,
    ) -> Result<ModelStatus, AiError> {
        let spec = self.spec_by_id(model_id)?.clone();
        validate_safe_filename(&spec.filename)?;
        let bytes = fs::read(source_path)?;
        let actual = sha256_hex(&bytes);
        let required = expected_sha256.unwrap_or(spec.expected_sha256.as_str());
        if !actual.eq_ignore_ascii_case(required) {
            return Err(AiError::ChecksumMismatch {
                model_id: model_id.to_string(),
                expected: required.to_string(),
                actual,
            });
        }
        fs::create_dir_all(&self.root_dir)?;
        let dest = self.root_dir.join(&spec.filename);
        fs::write(&dest, &bytes)?;
        Ok(ModelStatus {
            spec,
            installed: true,
            verified: true,
            local_path: dest.display().to_string(),
            bytes_on_disk: bytes.len() as u64,
            actual_sha256: Some(actual),
        })
    }

    /// Inspects one model's presence and verifies its SHA-256 checksum on disk.
    pub fn verify_model(&self, model_id: &str) -> Result<ModelStatus, AiError> {
        let spec = self.spec_by_id(model_id)?.clone();
        validate_safe_filename(&spec.filename)?;
        let path = self.root_dir.join(&spec.filename);
        if !path.exists() {
            return Ok(ModelStatus {
                spec,
                installed: false,
                verified: false,
                local_path: path.display().to_string(),
                bytes_on_disk: 0,
                actual_sha256: None,
            });
        }
        let bytes = fs::read(&path)?;
        let actual = sha256_hex(&bytes);
        let verified = actual.eq_ignore_ascii_case(&spec.expected_sha256);
        Ok(ModelStatus {
            spec,
            installed: true,
            verified,
            local_path: path.display().to_string(),
            bytes_on_disk: bytes.len() as u64,
            actual_sha256: Some(actual),
        })
    }

    /// Lists all models in the catalog with installation and verification status.
    pub fn list_models(&self) -> Result<Vec<ModelStatus>, AiError> {
        let mut out = Vec::with_capacity(self.catalog.len());
        for spec in &self.catalog {
            out.push(self.verify_model(&spec.id)?);
        }
        Ok(out)
    }
}

fn validate_safe_filename(name: &str) -> Result<(), AiError> {
    if name.trim().is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
    {
        return Err(AiError::InvalidInput(format!(
            "Unsafe model filename '{name}'."
        )));
    }
    Ok(())
}
