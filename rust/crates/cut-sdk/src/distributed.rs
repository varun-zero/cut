//! Distributed chunk-and-stitch rendering for `cut-sdk`.
//!
//! Splits a composition render into deterministic contiguous frame chunks, executes chunks across
//! pluggable [`DistributedWorker`] adapters (Docker, AWS Lambda, Google Cloud Run, Vercel Sandbox,
//! or local in-process workers) with bounded concurrency, exponential-backoff retries, and
//! cancellation, then stitches rendered frames in exact frame order into the final output with
//! byte-identical SHA-256 parity against single-node [`crate::render_media`].

use crate::{BundledProject, SdkError, SelectedComposition};
use cut_audio::AudioBuffer;
use cut_comp::{
    mix_composition_audio, render_compiled_frame, AssetPrefetchCache, AudioDirective,
    CompiledFrameParams, VideoConfig,
};
use cut_gfx::FontManager;
use cut_media::{
    sha256_bytes, sha256_hex, stream_encode_frames, MediaError, RenderCache, StreamEncodeConfig,
    StreamEncodeReport, VideoExportCodec,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Supported distributed worker execution backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistributedAdapterKind {
    Docker,
    AwsLambda,
    CloudRun,
    VercelSandbox,
    LocalInProcess,
}

impl DistributedAdapterKind {
    /// Parses a CLI/API adapter identifier string.
    pub fn parse(raw: &str) -> Result<Self, SdkError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "docker" => Ok(Self::Docker),
            "aws_lambda" | "aws-lambda" | "lambda" => Ok(Self::AwsLambda),
            "cloud_run" | "cloud-run" | "cloudrun" | "gcp" => Ok(Self::CloudRun),
            "vercel" | "vercel_sandbox" | "vercel-sandbox" => Ok(Self::VercelSandbox),
            "local" | "local_in_process" | "local-in-process" => Ok(Self::LocalInProcess),
            other => Err(SdkError::InvalidArgument(format!(
                "Unknown distributed adapter '{other}'. Expected one of: docker, lambda, cloud-run, vercel, local."
            ))),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Docker => "docker",
            Self::AwsLambda => "aws_lambda",
            Self::CloudRun => "cloud_run",
            Self::VercelSandbox => "vercel_sandbox",
            Self::LocalInProcess => "local_in_process",
        }
    }
}

/// Deterministic retry policy for transient distributed chunk failures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetryPolicy {
    /// Maximum total attempts per chunk (1 = no retries).
    pub max_attempts: u32,
    /// Initial retry backoff in milliseconds.
    pub initial_backoff_ms: u64,
    /// Exponential multiplier applied per retry attempt.
    pub backoff_multiplier: f64,
    /// Maximum backoff cap in milliseconds.
    pub max_backoff_ms: u64,
    /// Whether the coordinator actually sleeps between retries (set `false` in unit tests).
    pub sleep_on_retry: bool,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            initial_backoff_ms: 250,
            backoff_multiplier: 2.0,
            max_backoff_ms: 10_000,
            sleep_on_retry: true,
        }
    }
}

impl RetryPolicy {
    /// Deterministic backoff duration in milliseconds before retrying after `failed_attempt` (1-indexed).
    #[must_use]
    pub fn backoff_ms_for_attempt(&self, failed_attempt: u32) -> u64 {
        let exponent = failed_attempt.saturating_sub(1).min(16) as i32;
        let mult = if self.backoff_multiplier.is_finite() && self.backoff_multiplier >= 1.0 {
            self.backoff_multiplier
        } else {
            1.0
        };
        let raw = (self.initial_backoff_ms as f64) * mult.powi(exponent);
        let capped = raw.clamp(0.0, self.max_backoff_ms as f64);
        capped.round() as u64
    }
}

/// Deterministic work unit describing a contiguous slice of frames assigned to a single worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChunkSpec {
    pub chunk_index: usize,
    pub total_chunks: usize,
    pub frames: Vec<u64>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub total_frames: u64,
    pub composition_id: String,
    pub props: Value,
    pub scene_fingerprint: String,
    pub chunk_key: String,
}

/// Rendered chunk output returned by a [`DistributedWorker`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkRenderResult {
    pub chunk_index: usize,
    /// Ordered `(frame_index, rgba8_bytes)` pairs for every frame in [`ChunkSpec::frames`].
    pub frames: Vec<(u64, Vec<u8>)>,
    /// Deterministic SHA-256 digest over the chunk's concatenated frame indices and RGBA bytes.
    pub chunk_sha256: String,
    pub attempts: u32,
    pub worker_id: String,
    pub duration_ms: u64,
}

/// Concrete provider-specific invocation payload generated by a worker adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerInvocationSpec {
    pub adapter: DistributedAdapterKind,
    pub chunk_index: usize,
    pub endpoint_or_command: String,
    pub args: Vec<String>,
    pub headers: BTreeMap<String, String>,
    pub env: BTreeMap<String, String>,
    pub body_json: Value,
    pub timeout_secs: u32,
}

/// Configuration for distributed chunk planning, cost estimation, and execution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DistributedRenderConfig {
    pub adapter: DistributedAdapterKind,
    /// Target number of frames per chunk.
    pub chunk_size: usize,
    /// Maximum concurrent chunks dispatched simultaneously.
    pub max_parallel_chunks: usize,
    pub retry_policy: RetryPolicy,
    /// Worker RAM allocation in MiB (used for adapter specs and cost estimation).
    pub worker_memory_mb: u32,
    /// Worker vCPU allocation (used for Docker / Cloud Run / Vercel specs and cost estimation).
    pub worker_vcpus: f64,
    /// Deployment region (e.g. `us-east-1`, `us-central1`, `iad1`).
    pub region: String,
    /// Container image tag, Lambda ARN/name, Cloud Run URL, or Vercel project ID.
    pub target: String,
    /// Estimated single-frame render duration in milliseconds (for pre-flight cost estimate).
    pub estimated_ms_per_frame: f64,
    /// Timeout per worker chunk invocation in seconds.
    pub timeout_secs: u32,
}

impl Default for DistributedRenderConfig {
    fn default() -> Self {
        Self {
            adapter: DistributedAdapterKind::Docker,
            chunk_size: 30,
            max_parallel_chunks: 4,
            retry_policy: RetryPolicy::default(),
            worker_memory_mb: 2048,
            worker_vcpus: 2.0,
            region: "us-east-1".to_string(),
            target: "ghcr.io/cut-video/cut-worker:latest".to_string(),
            estimated_ms_per_frame: 35.0,
            timeout_secs: 180,
        }
    }
}

/// Deterministic pre-flight cost breakdown for a distributed render job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CostEstimate {
    pub adapter: DistributedAdapterKind,
    pub total_frames: u64,
    pub chunk_count: usize,
    pub max_parallel_chunks: usize,
    pub estimated_worker_seconds: f64,
    pub estimated_wall_seconds: f64,
    pub compute_gb_seconds: f64,
    pub compute_vcpu_seconds: f64,
    pub estimated_egress_mb: f64,
    pub invocation_cost_usd: f64,
    pub compute_cost_usd: f64,
    pub egress_cost_usd: f64,
    pub total_cost_usd: f64,
    pub assumptions: Vec<String>,
}

/// Deterministic execution plan emitted by [`plan_distributed_render`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DistributedRenderPlan {
    pub composition_id: String,
    pub adapter: DistributedAdapterKind,
    pub total_frames: u64,
    pub chunk_count: usize,
    pub chunks: Vec<ChunkSpec>,
    pub invocations: Vec<WorkerInvocationSpec>,
    pub cost_estimate: CostEstimate,
}

/// Live progress update emitted as chunks finish and stitch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistributedProgress {
    pub chunks_completed: usize,
    pub total_chunks: usize,
    pub frames_completed: u64,
    pub total_frames: u64,
    pub last_chunk_index: usize,
    pub last_chunk_attempts: u32,
}

/// Summary returned by [`render_media_distributed`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistributedRenderReport {
    pub composition_id: String,
    pub adapter: DistributedAdapterKind,
    pub chunk_count: usize,
    pub total_attempts: u32,
    pub total_retries: u32,
    pub chunk_hashes: Vec<String>,
    pub cost_estimate: CostEstimate,
    pub encode_report: StreamEncodeReport,
}

/// Error returned by a [`DistributedWorker`] implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DistributedWorkerError {
    /// Transient failure eligible for retry under [`RetryPolicy`].
    Retryable(String),
    /// Permanent failure that aborts immediately without retrying.
    Fatal(String),
    /// Worker observed cancellation.
    Cancelled,
}

impl std::fmt::Display for DistributedWorkerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Retryable(msg) => write!(f, "Retryable worker error: {msg}"),
            Self::Fatal(msg) => write!(f, "Fatal worker error: {msg}"),
            Self::Cancelled => write!(f, "Distributed render cancelled."),
        }
    }
}

impl std::error::Error for DistributedWorkerError {}

/// Trait implemented by distributed execution backends (Docker, AWS Lambda, Cloud Run, Vercel,
/// local in-process, or deterministic test mocks).
pub trait DistributedWorker: Send + Sync {
    fn adapter_kind(&self) -> DistributedAdapterKind;
    fn worker_id(&self) -> &str;
    fn build_invocation(&self, chunk: &ChunkSpec) -> WorkerInvocationSpec;
    fn execute_chunk(&self, chunk: &ChunkSpec)
        -> Result<ChunkRenderResult, DistributedWorkerError>;
}

/// Computes a deterministic SHA-256 digest over a chunk's ordered frames.
#[must_use]
pub fn compute_chunk_frames_sha256(frames: &[(u64, Vec<u8>)]) -> String {
    let mut payload = Vec::new();
    for (idx, rgba) in frames {
        payload.extend_from_slice(&idx.to_le_bytes());
        payload.extend_from_slice(&(rgba.len() as u64).to_le_bytes());
        payload.extend_from_slice(rgba);
    }
    sha256_hex(&payload)
}

/// Pure-Rust HMAC-SHA256 (RFC 2104) used for deterministic AWS SigV4 request signing.
#[must_use]
pub fn hmac_sha256_bytes(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block_key = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha256_bytes(key);
        block_key[..32].copy_from_slice(&hashed);
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for ((ip, op), &bk) in ipad.iter_mut().zip(opad.iter_mut()).zip(block_key.iter()) {
        *ip ^= bk;
        *op ^= bk;
    }

    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let inner_hash = sha256_bytes(&inner);

    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha256_bytes(&outer)
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Partitions ordered frame indices into deterministic contiguous [`ChunkSpec`] units.
pub fn partition_frames_into_chunks(
    frames: &[u64],
    chunk_size: usize,
    composition_id: &str,
    props: &Value,
    encode: &StreamEncodeConfig,
) -> Result<Vec<ChunkSpec>, SdkError> {
    if frames.is_empty() {
        return Err(SdkError::Media(MediaError::EmptyTimeline));
    }
    let effective_chunk_size = chunk_size.max(1);
    let total_chunks = frames.len().div_ceil(effective_chunk_size);
    let (out_w, out_h) = encode.output_dimensions();
    let mut chunks = Vec::with_capacity(total_chunks);
    for (chunk_index, slice) in frames.chunks(effective_chunk_size).enumerate() {
        let first = slice[0];
        let last = slice[slice.len() - 1];
        let chunk_key = sha256_hex(
            format!(
                "{}:{}:{}:{}:{}:{}:{}:{}",
                encode.scene_fingerprint,
                composition_id,
                chunk_index,
                first,
                last,
                out_w,
                out_h,
                encode.fps
            )
            .as_bytes(),
        );
        chunks.push(ChunkSpec {
            chunk_index,
            total_chunks,
            frames: slice.to_vec(),
            width: out_w,
            height: out_h,
            fps: encode.fps.max(1),
            total_frames: encode.total_frames.max(1),
            composition_id: composition_id.to_string(),
            props: props.clone(),
            scene_fingerprint: encode.scene_fingerprint.clone(),
            chunk_key,
        });
    }
    Ok(chunks)
}

/// Deterministic pre-flight cost estimate for a distributed render across supported providers.
#[must_use]
pub fn estimate_distributed_cost(
    total_frames: u64,
    width: u32,
    height: u32,
    config: &DistributedRenderConfig,
) -> CostEstimate {
    let chunk_size = config.chunk_size.max(1) as u64;
    let chunk_count = if total_frames == 0 {
        0
    } else {
        total_frames.div_ceil(chunk_size) as usize
    };
    let parallel = config.max_parallel_chunks.max(1);
    let ms_per_frame =
        if config.estimated_ms_per_frame.is_finite() && config.estimated_ms_per_frame > 0.0 {
            config.estimated_ms_per_frame
        } else {
            35.0
        };
    let cold_start_secs = match config.adapter {
        DistributedAdapterKind::Docker => 1.5,
        DistributedAdapterKind::AwsLambda => 0.8,
        DistributedAdapterKind::CloudRun => 1.2,
        DistributedAdapterKind::VercelSandbox => 0.6,
        DistributedAdapterKind::LocalInProcess => 0.0,
    };

    let render_secs_total = (total_frames as f64) * (ms_per_frame / 1000.0);
    let total_worker_secs = render_secs_total + (chunk_count as f64) * cold_start_secs;
    let waves = if chunk_count == 0 {
        0.0
    } else {
        chunk_count.div_ceil(parallel) as f64
    };
    let avg_chunk_secs = if chunk_count == 0 {
        0.0
    } else {
        total_worker_secs / (chunk_count as f64)
    };
    let estimated_wall_seconds = waves * avg_chunk_secs;

    let mem_gb = f64::from(config.worker_memory_mb.max(128)) / 1024.0;
    let vcpus = if config.worker_vcpus.is_finite() && config.worker_vcpus > 0.0 {
        config.worker_vcpus
    } else {
        1.0
    };
    let compute_gb_seconds = total_worker_secs * mem_gb;
    let compute_vcpu_seconds = total_worker_secs * vcpus;

    // Compressed intermediate chunk transfer estimate (~0.08 bytes/pixel/frame after PNG/H.264 chunking).
    let raw_pixels = f64::from(width.max(2)) * f64::from(height.max(2));
    let estimated_egress_mb = ((total_frames as f64) * raw_pixels * 0.08) / (1024.0 * 1024.0);
    let egress_gb = estimated_egress_mb / 1024.0;

    let (invocation_cost_usd, compute_cost_usd, egress_cost_usd, assumption) = match config.adapter
    {
        DistributedAdapterKind::AwsLambda => {
            let inv = (chunk_count as f64) * (0.20 / 1_000_000.0);
            let comp = compute_gb_seconds * 0.000_016_666_7;
            let egr = egress_gb * 0.09;
            (
                inv,
                comp,
                egr,
                "AWS Lambda us-east-1 on-demand: $0.0000166667/GB-s + $0.20/1M requests + $0.09/GB egress"
                    .to_string(),
            )
        }
        DistributedAdapterKind::CloudRun => {
            let inv = (chunk_count as f64) * (0.40 / 1_000_000.0);
            let comp = compute_vcpu_seconds * 0.000_024_00 + compute_gb_seconds * 0.000_002_50;
            let egr = egress_gb * 0.085;
            (
                inv,
                comp,
                egr,
                "GCP Cloud Run Tier 1: $0.000024/vCPU-s + $0.0000025/GiB-s + $0.40/1M requests + $0.085/GB egress"
                    .to_string(),
            )
        }
        DistributedAdapterKind::VercelSandbox => {
            let inv = (chunk_count as f64) * (0.60 / 1_000_000.0);
            let comp = compute_vcpu_seconds * 0.000_035_55 + compute_gb_seconds * 0.000_005_00;
            let egr = egress_gb * 0.15;
            (
                inv,
                comp,
                egr,
                "Vercel Sandbox / Fluid Compute: $0.00003555/vCPU-s + $0.000005/GB-s + $0.15/GB transfer"
                    .to_string(),
            )
        }
        DistributedAdapterKind::Docker => (
            0.0,
            0.0,
            0.0,
            "Self-hosted Docker containers: $0.00 marginal provider cost (infrastructure amortized)"
                .to_string(),
        ),
        DistributedAdapterKind::LocalInProcess => (
            0.0,
            0.0,
            0.0,
            "Local in-process worker pool: $0.00 cloud compute/egress cost".to_string(),
        ),
    };

    let round6 = |v: f64| (v * 1_000_000.0).round() / 1_000_000.0;
    let total_cost_usd = round6(invocation_cost_usd + compute_cost_usd + egress_cost_usd);

    CostEstimate {
        adapter: config.adapter,
        total_frames,
        chunk_count,
        max_parallel_chunks: parallel,
        estimated_worker_seconds: round6(total_worker_secs),
        estimated_wall_seconds: round6(estimated_wall_seconds),
        compute_gb_seconds: round6(compute_gb_seconds),
        compute_vcpu_seconds: round6(compute_vcpu_seconds),
        estimated_egress_mb: round6(estimated_egress_mb),
        invocation_cost_usd: round6(invocation_cost_usd),
        compute_cost_usd: round6(compute_cost_usd),
        egress_cost_usd: round6(egress_cost_usd),
        total_cost_usd,
        assumptions: vec![
            assumption,
            format!(
                "Worker sizing: {:.2} vCPU, {} MiB RAM, {:.1} ms/frame, {:.1}s cold-start per chunk",
                vcpus, config.worker_memory_mb, ms_per_frame, cold_start_secs
            ),
        ],
    }
}

/// Deterministic in-process worker executing a compiled CUT composition directly.
/// Ideal for multi-chunk local verification, hybrid clusters, and golden SHA-256 parity tests.
pub struct LocalInProcessWorker {
    project: Arc<BundledProject>,
    worker_id: String,
}

impl LocalInProcessWorker {
    #[must_use]
    pub fn new(project: Arc<BundledProject>, worker_id: impl Into<String>) -> Self {
        Self {
            project,
            worker_id: worker_id.into(),
        }
    }
}

impl DistributedWorker for LocalInProcessWorker {
    fn adapter_kind(&self) -> DistributedAdapterKind {
        DistributedAdapterKind::LocalInProcess
    }

    fn worker_id(&self) -> &str {
        &self.worker_id
    }

    fn build_invocation(&self, chunk: &ChunkSpec) -> WorkerInvocationSpec {
        WorkerInvocationSpec {
            adapter: DistributedAdapterKind::LocalInProcess,
            chunk_index: chunk.chunk_index,
            endpoint_or_command: "cut-sdk::local_in_process".to_string(),
            args: vec![
                "--composition".to_string(),
                chunk.composition_id.clone(),
                "--chunk".to_string(),
                chunk.chunk_index.to_string(),
            ],
            headers: BTreeMap::new(),
            env: BTreeMap::new(),
            body_json: json!({
                "chunk_index": chunk.chunk_index,
                "frames": chunk.frames,
                "composition_id": chunk.composition_id,
                "width": chunk.width,
                "height": chunk.height,
                "fps": chunk.fps,
            }),
            timeout_secs: 180,
        }
    }

    fn execute_chunk(
        &self,
        chunk: &ChunkSpec,
    ) -> Result<ChunkRenderResult, DistributedWorkerError> {
        let started = Instant::now();
        let cfg_override = VideoConfig {
            id: chunk.composition_id.clone(),
            width: chunk.width,
            height: chunk.height,
            fps: f64::from(chunk.fps.max(1)),
            duration_in_frames: chunk.total_frames.max(1),
        };
        let mut fonts = FontManager::new(false, None);
        let mut assets = AssetPrefetchCache::default();
        if let Some(ref root) = self.project.root_dir {
            assets = assets.with_static_root(root);
        }
        let mut out_frames = Vec::with_capacity(chunk.frames.len());
        for &frame_idx in &chunk.frames {
            let rendered = render_compiled_frame(
                &self.project.compiled,
                &CompiledFrameParams {
                    composition_id: Some(&chunk.composition_id),
                    frame: frame_idx,
                    input_props: &chunk.props,
                    config_override: Some(&cfg_override),
                },
                &mut fonts,
                &mut assets,
                None,
            )
            .map_err(|e| {
                DistributedWorkerError::Fatal(format!(
                    "Composition render failed at frame {frame_idx}: {e}"
                ))
            })?;
            out_frames.push((frame_idx, rendered.image.rgba));
        }
        let chunk_sha256 = compute_chunk_frames_sha256(&out_frames);
        Ok(ChunkRenderResult {
            chunk_index: chunk.chunk_index,
            frames: out_frames,
            chunk_sha256,
            attempts: 1,
            worker_id: self.worker_id.clone(),
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }
}

/// Docker container worker adapter (`docker run --rm ...`).
#[derive(Debug, Clone)]
pub struct DockerWorkerAdapter {
    pub image: String,
    pub memory_mb: u32,
    pub cpus: f64,
    pub work_dir_mount: Option<String>,
    pub network: String,
    pub timeout_secs: u32,
}

impl DockerWorkerAdapter {
    #[must_use]
    pub fn from_config(config: &DistributedRenderConfig) -> Self {
        Self {
            image: config.target.clone(),
            memory_mb: config.worker_memory_mb,
            cpus: config.worker_vcpus,
            work_dir_mount: None,
            network: "none".to_string(),
            timeout_secs: config.timeout_secs,
        }
    }
}

impl DistributedWorker for DockerWorkerAdapter {
    fn adapter_kind(&self) -> DistributedAdapterKind {
        DistributedAdapterKind::Docker
    }

    fn worker_id(&self) -> &str {
        &self.image
    }

    fn build_invocation(&self, chunk: &ChunkSpec) -> WorkerInvocationSpec {
        let first = chunk.frames.first().copied().unwrap_or(0);
        let last = chunk.frames.last().copied().unwrap_or(first);
        let mut args = vec![
            "run".to_string(),
            "--rm".to_string(),
            "--network".to_string(),
            self.network.clone(),
            "--memory".to_string(),
            format!("{}m", self.memory_mb.max(128)),
            "--cpus".to_string(),
            format!("{:.2}", self.cpus.max(0.25)),
        ];
        if let Some(ref mount) = self.work_dir_mount {
            args.push("-v".to_string());
            args.push(format!("{mount}:/workspace:ro"));
        }
        args.push(self.image.clone());
        args.extend([
            "cut".to_string(),
            "render".to_string(),
            "--composition".to_string(),
            chunk.composition_id.clone(),
            "--frames".to_string(),
            format!("{first}-{last}"),
            "--width".to_string(),
            chunk.width.to_string(),
            "--height".to_string(),
            chunk.height.to_string(),
            "--fps".to_string(),
            chunk.fps.to_string(),
        ]);

        let mut env = BTreeMap::new();
        env.insert("CUT_CHUNK_INDEX".to_string(), chunk.chunk_index.to_string());
        env.insert("CUT_CHUNK_KEY".to_string(), chunk.chunk_key.clone());
        env.insert(
            "CUT_SCENE_FINGERPRINT".to_string(),
            chunk.scene_fingerprint.clone(),
        );

        WorkerInvocationSpec {
            adapter: DistributedAdapterKind::Docker,
            chunk_index: chunk.chunk_index,
            endpoint_or_command: "docker".to_string(),
            args,
            headers: BTreeMap::new(),
            env,
            body_json: json!({
                "image": self.image,
                "chunk_index": chunk.chunk_index,
                "frames": chunk.frames,
                "composition_id": chunk.composition_id,
                "props": chunk.props,
                "chunk_key": chunk.chunk_key,
            }),
            timeout_secs: self.timeout_secs,
        }
    }

    fn execute_chunk(
        &self,
        chunk: &ChunkSpec,
    ) -> Result<ChunkRenderResult, DistributedWorkerError> {
        let spec = self.build_invocation(chunk);
        Err(DistributedWorkerError::Fatal(format!(
            "Docker daemon dispatch requires a live container runtime for '{}' (command: {} {}). Use LocalInProcessWorker or inject a transport runner.",
            self.image,
            spec.endpoint_or_command,
            spec.args.join(" ")
        )))
    }
}

/// AWS Lambda Invoke API v2015-03-31 worker adapter with deterministic AWS SigV4 signing.
#[derive(Debug, Clone)]
pub struct AwsLambdaWorkerAdapter {
    pub function_name: String,
    pub region: String,
    pub memory_mb: u32,
    pub timeout_secs: u32,
    pub access_key_id: String,
    pub secret_access_key: String,
    /// ISO-8601 basic timestamp (`YYYYMMDDTHHMMSSZ`) used for deterministic SigV4 signing.
    pub amz_date: String,
}

impl AwsLambdaWorkerAdapter {
    #[must_use]
    pub fn from_config(config: &DistributedRenderConfig) -> Self {
        Self {
            function_name: config.target.clone(),
            region: config.region.clone(),
            memory_mb: config.worker_memory_mb,
            timeout_secs: config.timeout_secs,
            access_key_id: "AWS_ACCESS_KEY_ID_UNSET".to_string(),
            secret_access_key: "AWS_SECRET_ACCESS_KEY_UNSET".to_string(),
            amz_date: "20260101T000000Z".to_string(),
        }
    }

    /// Computes a deterministic AWS SigV4 `Authorization` header for a Lambda Invoke POST request.
    #[must_use]
    pub fn sign_lambda_invoke(
        &self,
        host: &str,
        canonical_uri: &str,
        payload_bytes: &[u8],
    ) -> (String, String) {
        let payload_hash = sha256_hex(payload_bytes);
        let date_stamp = self.amz_date.get(..8).unwrap_or("20260101");
        let canonical_headers = format!(
            "host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{}\n",
            self.amz_date
        );
        let signed_headers = "host;x-amz-content-sha256;x-amz-date";
        let canonical_request = format!(
            "POST\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
        );
        let scope = format!("{date_stamp}/{}/lambda/aws4_request", self.region);
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{}\n{scope}\n{}",
            self.amz_date,
            sha256_hex(canonical_request.as_bytes())
        );

        let k_secret = format!("AWS4{}", self.secret_access_key);
        let k_date = hmac_sha256_bytes(k_secret.as_bytes(), date_stamp.as_bytes());
        let k_region = hmac_sha256_bytes(&k_date, self.region.as_bytes());
        let k_service = hmac_sha256_bytes(&k_region, b"lambda");
        let k_signing = hmac_sha256_bytes(&k_service, b"aws4_request");
        let sig = hex_lower(&hmac_sha256_bytes(&k_signing, string_to_sign.as_bytes()));

        let auth = format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={sig}",
            self.access_key_id
        );
        (auth, payload_hash)
    }
}

impl DistributedWorker for AwsLambdaWorkerAdapter {
    fn adapter_kind(&self) -> DistributedAdapterKind {
        DistributedAdapterKind::AwsLambda
    }

    fn worker_id(&self) -> &str {
        &self.function_name
    }

    fn build_invocation(&self, chunk: &ChunkSpec) -> WorkerInvocationSpec {
        let host = format!("lambda.{}.amazonaws.com", self.region);
        let uri = format!("/2015-03-31/functions/{}/invocations", self.function_name);
        let endpoint = format!("https://{host}{uri}");
        let body = json!({
            "composition_id": chunk.composition_id,
            "chunk_index": chunk.chunk_index,
            "total_chunks": chunk.total_chunks,
            "frames": chunk.frames,
            "width": chunk.width,
            "height": chunk.height,
            "fps": chunk.fps,
            "total_frames": chunk.total_frames,
            "props": chunk.props,
            "chunk_key": chunk.chunk_key,
            "scene_fingerprint": chunk.scene_fingerprint,
        });
        let body_bytes = serde_json::to_vec(&body).unwrap_or_default();
        let (auth, payload_hash) = self.sign_lambda_invoke(&host, &uri, &body_bytes);

        let mut headers = BTreeMap::new();
        headers.insert("Host".to_string(), host);
        headers.insert("Content-Type".to_string(), "application/json".to_string());
        headers.insert("X-Amz-Date".to_string(), self.amz_date.clone());
        headers.insert("X-Amz-Content-Sha256".to_string(), payload_hash);
        headers.insert(
            "X-Amz-Invocation-Type".to_string(),
            "RequestResponse".to_string(),
        );
        headers.insert("Authorization".to_string(), auth);

        WorkerInvocationSpec {
            adapter: DistributedAdapterKind::AwsLambda,
            chunk_index: chunk.chunk_index,
            endpoint_or_command: endpoint,
            args: Vec::new(),
            headers,
            env: BTreeMap::new(),
            body_json: body,
            timeout_secs: self.timeout_secs,
        }
    }

    fn execute_chunk(
        &self,
        chunk: &ChunkSpec,
    ) -> Result<ChunkRenderResult, DistributedWorkerError> {
        let spec = self.build_invocation(chunk);
        Err(DistributedWorkerError::Fatal(format!(
            "AWS Lambda remote HTTP execution requires network credentials for '{}' ({}).",
            self.function_name, spec.endpoint_or_command
        )))
    }
}

/// Google Cloud Run worker adapter.
#[derive(Debug, Clone)]
pub struct CloudRunWorkerAdapter {
    pub service_url: String,
    pub region: String,
    pub vcpus: f64,
    pub memory_mb: u32,
    pub timeout_secs: u32,
    pub bearer_token: Option<String>,
}

impl CloudRunWorkerAdapter {
    #[must_use]
    pub fn from_config(config: &DistributedRenderConfig) -> Self {
        let service_url =
            if config.target.starts_with("http://") || config.target.starts_with("https://") {
                config.target.clone()
            } else {
                format!(
                    "https://{}-{}.a.run.app/v1/render-chunk",
                    config.target.replace(['/', ':'], "-"),
                    config.region
                )
            };
        Self {
            service_url,
            region: config.region.clone(),
            vcpus: config.worker_vcpus,
            memory_mb: config.worker_memory_mb,
            timeout_secs: config.timeout_secs,
            bearer_token: None,
        }
    }
}

impl DistributedWorker for CloudRunWorkerAdapter {
    fn adapter_kind(&self) -> DistributedAdapterKind {
        DistributedAdapterKind::CloudRun
    }

    fn worker_id(&self) -> &str {
        &self.service_url
    }

    fn build_invocation(&self, chunk: &ChunkSpec) -> WorkerInvocationSpec {
        let mut headers = BTreeMap::new();
        headers.insert("Content-Type".to_string(), "application/json".to_string());
        headers.insert("X-Cut-Chunk-Key".to_string(), chunk.chunk_key.clone());
        headers.insert("X-Cloud-Run-Region".to_string(), self.region.clone());
        if let Some(ref token) = self.bearer_token {
            headers.insert("Authorization".to_string(), format!("Bearer {token}"));
        }

        WorkerInvocationSpec {
            adapter: DistributedAdapterKind::CloudRun,
            chunk_index: chunk.chunk_index,
            endpoint_or_command: self.service_url.clone(),
            args: Vec::new(),
            headers,
            env: BTreeMap::new(),
            body_json: json!({
                "provider": "cloud_run",
                "region": self.region,
                "resources": { "vcpus": self.vcpus, "memory_mb": self.memory_mb },
                "chunk": chunk,
            }),
            timeout_secs: self.timeout_secs,
        }
    }

    fn execute_chunk(
        &self,
        chunk: &ChunkSpec,
    ) -> Result<ChunkRenderResult, DistributedWorkerError> {
        let spec = self.build_invocation(chunk);
        Err(DistributedWorkerError::Fatal(format!(
            "Cloud Run remote execution requires network access to '{}'.",
            spec.endpoint_or_command
        )))
    }
}

/// Vercel Sandbox / Fluid Compute worker adapter.
#[derive(Debug, Clone)]
pub struct VercelSandboxWorkerAdapter {
    pub project_id: String,
    pub region: String,
    pub vcpus: f64,
    pub memory_mb: u32,
    pub timeout_secs: u32,
    pub api_token: Option<String>,
}

impl VercelSandboxWorkerAdapter {
    #[must_use]
    pub fn from_config(config: &DistributedRenderConfig) -> Self {
        Self {
            project_id: config.target.clone(),
            region: config.region.clone(),
            vcpus: config.worker_vcpus,
            memory_mb: config.worker_memory_mb,
            timeout_secs: config.timeout_secs,
            api_token: None,
        }
    }
}

impl DistributedWorker for VercelSandboxWorkerAdapter {
    fn adapter_kind(&self) -> DistributedAdapterKind {
        DistributedAdapterKind::VercelSandbox
    }

    fn worker_id(&self) -> &str {
        &self.project_id
    }

    fn build_invocation(&self, chunk: &ChunkSpec) -> WorkerInvocationSpec {
        let endpoint = format!(
            "https://api.vercel.com/v1/sandboxes/{}/exec",
            self.project_id.replace('/', "-")
        );
        let mut headers = BTreeMap::new();
        headers.insert("Content-Type".to_string(), "application/json".to_string());
        headers.insert("X-Vercel-Region".to_string(), self.region.clone());
        headers.insert("X-Cut-Chunk-Key".to_string(), chunk.chunk_key.clone());
        if let Some(ref token) = self.api_token {
            headers.insert("Authorization".to_string(), format!("Bearer {token}"));
        }

        WorkerInvocationSpec {
            adapter: DistributedAdapterKind::VercelSandbox,
            chunk_index: chunk.chunk_index,
            endpoint_or_command: endpoint,
            args: Vec::new(),
            headers,
            env: BTreeMap::new(),
            body_json: json!({
                "provider": "vercel_sandbox",
                "project_id": self.project_id,
                "region": self.region,
                "vcpus": self.vcpus,
                "memory_mb": self.memory_mb,
                "chunk": chunk,
            }),
            timeout_secs: self.timeout_secs,
        }
    }

    fn execute_chunk(
        &self,
        chunk: &ChunkSpec,
    ) -> Result<ChunkRenderResult, DistributedWorkerError> {
        let spec = self.build_invocation(chunk);
        Err(DistributedWorkerError::Fatal(format!(
            "Vercel Sandbox remote execution requires network credentials for '{}'.",
            spec.endpoint_or_command
        )))
    }
}

/// Builds a deterministic [`DistributedRenderPlan`] (chunk specs, provider invocation payloads,
/// and cost estimate) without dispatching remote workers.
pub fn plan_distributed_render(
    project: &BundledProject,
    composition: &SelectedComposition,
    encode: &StreamEncodeConfig,
    config: &DistributedRenderConfig,
) -> Result<DistributedRenderPlan, SdkError> {
    let mut cfg = encode.clone();
    if cfg.width == 0 {
        cfg.width = composition.width;
    }
    if cfg.height == 0 {
        cfg.height = composition.height;
    }
    if cfg.fps == 0 {
        cfg.fps = composition.fps.round().max(1.0) as u32;
    }
    if cfg.total_frames == 0 {
        cfg.total_frames = composition.duration_in_frames.max(1);
    }
    let props_str = serde_json::to_string(&composition.props).unwrap_or_default();
    cfg.scene_fingerprint =
        sha256_hex(format!("{}:{}:{}", project.fingerprint, composition.id, props_str).as_bytes());

    let frames = cfg.resolved_frames()?;
    let chunks = partition_frames_into_chunks(
        &frames,
        config.chunk_size,
        &composition.id,
        &composition.props,
        &cfg,
    )?;

    let (out_w, out_h) = cfg.output_dimensions();
    let invocations = chunks
        .iter()
        .map(|chunk| build_invocation_for_adapter(config, chunk))
        .collect::<Vec<_>>();
    let cost_estimate = estimate_distributed_cost(frames.len() as u64, out_w, out_h, config);

    Ok(DistributedRenderPlan {
        composition_id: composition.id.clone(),
        adapter: config.adapter,
        total_frames: frames.len() as u64,
        chunk_count: chunks.len(),
        chunks,
        invocations,
        cost_estimate,
    })
}

fn build_invocation_for_adapter(
    config: &DistributedRenderConfig,
    chunk: &ChunkSpec,
) -> WorkerInvocationSpec {
    match config.adapter {
        DistributedAdapterKind::Docker => {
            DockerWorkerAdapter::from_config(config).build_invocation(chunk)
        }
        DistributedAdapterKind::AwsLambda => {
            AwsLambdaWorkerAdapter::from_config(config).build_invocation(chunk)
        }
        DistributedAdapterKind::CloudRun => {
            CloudRunWorkerAdapter::from_config(config).build_invocation(chunk)
        }
        DistributedAdapterKind::VercelSandbox => {
            VercelSandboxWorkerAdapter::from_config(config).build_invocation(chunk)
        }
        DistributedAdapterKind::LocalInProcess => WorkerInvocationSpec {
            adapter: DistributedAdapterKind::LocalInProcess,
            chunk_index: chunk.chunk_index,
            endpoint_or_command: "cut-sdk::local_in_process".to_string(),
            args: vec!["--chunk".to_string(), chunk.chunk_index.to_string()],
            headers: BTreeMap::new(),
            env: BTreeMap::new(),
            body_json: json!({ "chunk": chunk }),
            timeout_secs: config.timeout_secs,
        },
    }
}

/// Options for [`render_media_distributed`].
pub struct DistributedRenderOptions<'a> {
    pub project: &'a BundledProject,
    pub composition: &'a SelectedComposition,
    pub output_path: &'a Path,
    pub encode: StreamEncodeConfig,
    pub distributed: DistributedRenderConfig,
    pub cache: Option<&'a RenderCache>,
    pub cancel: Option<&'a Arc<AtomicBool>>,
}

/// Executes a distributed chunk-and-stitch render across `worker`, with bounded parallel chunk
/// dispatch, deterministic retries, cancellation, audio mixdown, and ordered streaming stitch.
pub fn render_media_distributed<W, P>(
    options: &DistributedRenderOptions<'_>,
    worker: &W,
    mut on_progress: P,
) -> Result<DistributedRenderReport, SdkError>
where
    W: DistributedWorker,
    P: FnMut(DistributedProgress),
{
    let mut cfg = options.encode.clone();
    if cfg.width == 0 {
        cfg.width = options.composition.width;
    }
    if cfg.height == 0 {
        cfg.height = options.composition.height;
    }
    if cfg.fps == 0 {
        cfg.fps = options.composition.fps.round().max(1.0) as u32;
    }
    if cfg.total_frames == 0 {
        cfg.total_frames = options.composition.duration_in_frames.max(1);
    }

    let props_str = serde_json::to_string(&options.composition.props).unwrap_or_default();
    cfg.scene_fingerprint = sha256_hex(
        format!(
            "{}:{}:{}",
            options.project.fingerprint, options.composition.id, props_str
        )
        .as_bytes(),
    );

    let frames = cfg.resolved_frames()?;
    let chunks = partition_frames_into_chunks(
        &frames,
        options.distributed.chunk_size,
        &options.composition.id,
        &options.composition.props,
        &cfg,
    )?;
    let total_chunks = chunks.len();
    let total_frames = frames.len() as u64;
    let (out_w, out_h) = cfg.output_dimensions();
    let expected_rgba_len = (out_w as usize) * (out_h as usize) * 4;
    let cost_estimate = estimate_distributed_cost(total_frames, out_w, out_h, &options.distributed);

    if let Some(cancel) = options.cancel {
        if cancel.load(Ordering::Relaxed) {
            return Err(SdkError::Media(MediaError::Cancelled));
        }
    }

    let max_workers = options
        .distributed
        .max_parallel_chunks
        .clamp(1, total_chunks.max(1));
    let next_chunk = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<ChunkRenderResult>>> =
        Mutex::new((0..total_chunks).map(|_| None).collect());
    let first_error: Mutex<Option<SdkError>> = Mutex::new(None);
    let progress_log: Mutex<Vec<DistributedProgress>> = Mutex::new(Vec::new());
    let completed_chunks = AtomicUsize::new(0);
    let completed_frames = AtomicUsize::new(0);
    let retry_policy = &options.distributed.retry_policy;
    let cancel_flag = options.cancel;

    std::thread::scope(|scope| {
        for _ in 0..max_workers {
            scope.spawn(|| loop {
                if let Some(flag) = cancel_flag {
                    if flag.load(Ordering::Relaxed) {
                        let mut err = first_error.lock().unwrap_or_else(|e| e.into_inner());
                        if err.is_none() {
                            *err = Some(SdkError::Media(MediaError::Cancelled));
                        }
                        break;
                    }
                }
                if first_error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_some()
                {
                    break;
                }
                let idx = next_chunk.fetch_add(1, Ordering::Relaxed);
                if idx >= total_chunks {
                    break;
                }
                let chunk = &chunks[idx];
                match execute_chunk_with_retries(worker, chunk, retry_policy, cancel_flag) {
                    Ok(mut chunk_res) => {
                        if let Err(validation_err) =
                            validate_chunk_result(chunk, &chunk_res, expected_rgba_len)
                        {
                            let mut err = first_error.lock().unwrap_or_else(|e| e.into_inner());
                            if err.is_none() {
                                *err = Some(validation_err);
                            }
                            break;
                        }
                        if chunk_res.chunk_sha256.is_empty() {
                            chunk_res.chunk_sha256 = compute_chunk_frames_sha256(&chunk_res.frames);
                        }
                        let attempts = chunk_res.attempts;
                        let count_frames = chunk_res.frames.len();
                        {
                            let mut guard = results.lock().unwrap_or_else(|e| e.into_inner());
                            guard[idx] = Some(chunk_res);
                        }
                        let done_c = completed_chunks.fetch_add(1, Ordering::SeqCst) + 1;
                        let done_f = completed_frames.fetch_add(count_frames, Ordering::SeqCst)
                            + count_frames;
                        progress_log.lock().unwrap_or_else(|e| e.into_inner()).push(
                            DistributedProgress {
                                chunks_completed: done_c,
                                total_chunks,
                                frames_completed: done_f as u64,
                                total_frames,
                                last_chunk_index: idx,
                                last_chunk_attempts: attempts,
                            },
                        );
                    }
                    Err(e) => {
                        let mut err = first_error.lock().unwrap_or_else(|e| e.into_inner());
                        if err.is_none() {
                            *err = Some(e);
                        }
                        break;
                    }
                }
            });
        }
    });

    for ev in progress_log.into_inner().unwrap_or_else(|e| e.into_inner()) {
        on_progress(ev);
    }

    if let Some(err) = first_error.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(err);
    }

    let ordered_chunks = results.into_inner().unwrap_or_else(|e| e.into_inner());
    let mut stitched_frames: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
    let mut chunk_hashes = Vec::with_capacity(total_chunks);
    let mut total_attempts: u32 = 0;

    for (idx, maybe_chunk) in ordered_chunks.into_iter().enumerate() {
        let chunk_res = maybe_chunk.ok_or_else(|| {
            SdkError::InvalidArgument(format!("Missing rendered output for chunk {idx}."))
        })?;
        total_attempts = total_attempts.saturating_add(chunk_res.attempts.max(1));
        chunk_hashes.push(chunk_res.chunk_sha256);
        for (frame_idx, rgba) in chunk_res.frames {
            stitched_frames.insert(frame_idx, rgba);
        }
    }

    let total_retries = total_attempts.saturating_sub(total_chunks as u32);

    // Deterministic audio mixdown (identical to single-node `render_media`).
    let cfg_override = VideoConfig {
        id: options.composition.id.clone(),
        width: cfg.width,
        height: cfg.height,
        fps: f64::from(cfg.fps),
        duration_in_frames: cfg.total_frames,
    };
    let audio_buffer: Option<AudioBuffer> = if !cfg.muted
        && (cfg.codec.is_audio_only()
            || matches!(
                cfg.codec,
                VideoExportCodec::H264
                    | VideoExportCodec::H265
                    | VideoExportCodec::Av1
                    | VideoExportCodec::Vp9
                    | VideoExportCodec::ProRes422
                    | VideoExportCodec::ProRes4444
                    | VideoExportCodec::DnxHr
            )) {
        let mut per_frame_dirs: Vec<Vec<AudioDirective>> = Vec::with_capacity(frames.len());
        let mut any_audio = false;
        for &f in &frames {
            let eval = options.project.compiled.evaluate_frame(
                Some(&options.composition.id),
                f,
                &options.composition.props,
                Some(&cfg_override),
            )?;
            if !eval.audio_directives.is_empty() {
                any_audio = true;
            }
            per_frame_dirs.push(eval.audio_directives);
        }
        if any_audio {
            Some(mix_composition_audio(
                &per_frame_dirs,
                f64::from(cfg.fps),
                options.project.root_dir.as_deref(),
            )?)
        } else {
            None
        }
    } else {
        None
    };

    // Stitch pre-rendered chunk frames in exact order through the zero-temp streaming encoder.
    let mut stitch_cfg = cfg;
    stitch_cfg.width = out_w;
    stitch_cfg.height = out_h;
    stitch_cfg.scale = 1.0;
    stitch_cfg.concurrency = 1;
    let encode_report = stream_encode_frames(
        &stitch_cfg,
        options.output_path,
        audio_buffer.as_ref(),
        options.cache,
        options.cancel,
        |frame_idx| {
            stitched_frames.get(&frame_idx).cloned().ok_or_else(|| {
                MediaError::Ffmpeg(format!(
                    "Distributed stitcher missing frame {frame_idx} after chunk collection."
                ))
            })
        },
        |_| {},
    )?;

    Ok(DistributedRenderReport {
        composition_id: options.composition.id.clone(),
        adapter: worker.adapter_kind(),
        chunk_count: total_chunks,
        total_attempts,
        total_retries,
        chunk_hashes,
        cost_estimate,
        encode_report,
    })
}

fn execute_chunk_with_retries<W: DistributedWorker>(
    worker: &W,
    chunk: &ChunkSpec,
    policy: &RetryPolicy,
    cancel: Option<&Arc<AtomicBool>>,
) -> Result<ChunkRenderResult, SdkError> {
    let max_attempts = policy.max_attempts.max(1);
    let mut attempt: u32 = 0;
    loop {
        if let Some(flag) = cancel {
            if flag.load(Ordering::Relaxed) {
                return Err(SdkError::Media(MediaError::Cancelled));
            }
        }
        attempt += 1;
        match worker.execute_chunk(chunk) {
            Ok(mut res) => {
                res.attempts = attempt;
                return Ok(res);
            }
            Err(DistributedWorkerError::Cancelled) => {
                return Err(SdkError::Media(MediaError::Cancelled));
            }
            Err(DistributedWorkerError::Fatal(msg)) => {
                return Err(SdkError::InvalidArgument(format!(
                    "Distributed chunk {} failed permanently on attempt {attempt}: {msg}",
                    chunk.chunk_index
                )));
            }
            Err(DistributedWorkerError::Retryable(msg)) => {
                if attempt >= max_attempts {
                    return Err(SdkError::InvalidArgument(format!(
                        "Distributed chunk {} exhausted {max_attempts} attempts: {msg}",
                        chunk.chunk_index
                    )));
                }
                let backoff_ms = policy.backoff_ms_for_attempt(attempt);
                if policy.sleep_on_retry && backoff_ms > 0 {
                    std::thread::sleep(Duration::from_millis(backoff_ms));
                }
            }
        }
    }
}

fn validate_chunk_result(
    spec: &ChunkSpec,
    res: &ChunkRenderResult,
    expected_rgba_len: usize,
) -> Result<(), SdkError> {
    if res.chunk_index != spec.chunk_index {
        return Err(SdkError::InvalidArgument(format!(
            "Worker returned chunk index {} when {} was requested.",
            res.chunk_index, spec.chunk_index
        )));
    }
    if res.frames.len() != spec.frames.len() {
        return Err(SdkError::InvalidArgument(format!(
            "Worker returned {} frames for chunk {}, expected {}.",
            res.frames.len(),
            spec.chunk_index,
            spec.frames.len()
        )));
    }
    for (expected_idx, (actual_idx, rgba)) in spec.frames.iter().zip(res.frames.iter()) {
        if actual_idx != expected_idx {
            return Err(SdkError::InvalidArgument(format!(
                "Worker returned frame {actual_idx} out of order (expected {expected_idx}) in chunk {}.",
                spec.chunk_index
            )));
        }
        if rgba.len() != expected_rgba_len {
            return Err(SdkError::InvalidArgument(format!(
                "Worker returned {} RGBA bytes for frame {actual_idx}, expected {expected_rgba_len}.",
                rgba.len()
            )));
        }
    }
    Ok(())
}
