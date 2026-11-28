//! Bounded async render job queue with cancellation, SSE/WebSocket progress broadcast,
//! S3-compatible artifact upload, and signed webhook delivery.

use crate::storage::{ObjectStorage, UploadedObject};
use crate::webhook::{deliver_signed_webhook, WebhookDeliveryRecord};
use cut_media::{FrameRangeSpec, RenderCache, StreamEncodeConfig, VideoExportCodec};
use cut_sdk::{bundle, render_media, select_composition, BundleOptions, RenderMediaOptions};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use thiserror::Error;
use tokio::sync::{broadcast, Semaphore};

/// Lifecycle state of a render job in [`RenderJobQueue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderJobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl RenderJobStatus {
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// Request payload accepted by `POST /api/v1/jobs`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderJobRequest {
    pub entry_path: String,
    #[serde(default)]
    pub virtual_files: BTreeMap<String, String>,
    #[serde(default)]
    pub composition_id: Option<String>,
    #[serde(default)]
    pub props: Value,
    #[serde(default)]
    pub codec: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<u32>,
    #[serde(default)]
    pub frames: Option<String>,
    #[serde(default)]
    pub concurrency: Option<usize>,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub output_key: Option<String>,
    #[serde(default)]
    pub webhook_url: Option<String>,
    #[serde(default)]
    pub webhook_secret: Option<String>,
}

/// Real-time progress event streamed over SSE (`GET /api/v1/jobs/{id}/events`) and WebSocket
/// (`GET /api/v1/jobs/{id}/ws`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobProgressEvent {
    pub job_id: String,
    pub status: RenderJobStatus,
    pub completed_frames: u64,
    pub total_frames: u64,
    pub progress_ratio: f64,
    pub message: Option<String>,
}

/// Persistent snapshot of a render job returned by the HTTP API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderJobRecord {
    pub id: String,
    pub status: RenderJobStatus,
    pub composition_id: Option<String>,
    pub codec: String,
    pub completed_frames: u64,
    pub total_frames: u64,
    pub progress_ratio: f64,
    pub output_sha256: Option<String>,
    pub uploaded_object: Option<UploadedObject>,
    pub webhook_deliveries: Vec<WebhookDeliveryRecord>,
    pub error: Option<String>,
}

/// Errors produced by queue operations.
#[derive(Debug, Error)]
pub enum JobQueueError {
    #[error("Invalid job request: {0}")]
    InvalidRequest(String),
    #[error("Job '{0}' not found.")]
    NotFound(String),
}

/// Runtime configuration for [`RenderJobQueue`].
#[derive(Debug, Clone)]
pub struct RenderServerConfig {
    pub max_concurrent_jobs: usize,
    pub work_dir: PathBuf,
    pub api_token: Option<String>,
    pub default_webhook_secret: String,
    /// When `false` (production default), loopback/private/link-local webhook URLs are rejected.
    pub allow_loopback_webhooks: bool,
}

impl RenderServerConfig {
    #[must_use]
    pub fn new(work_dir: impl Into<PathBuf>) -> Self {
        Self {
            max_concurrent_jobs: 2,
            work_dir: work_dir.into(),
            api_token: None,
            default_webhook_secret: "cut-webhook-secret".to_string(),
            allow_loopback_webhooks: false,
        }
    }
}

struct JobEntry {
    record: RenderJobRecord,
    cancel: Arc<AtomicBool>,
    tx: broadcast::Sender<JobProgressEvent>,
}

/// Thread-safe async render job queue powering `cut-server`.
pub struct RenderJobQueue {
    config: RenderServerConfig,
    storage: Arc<dyn ObjectStorage>,
    cache: Arc<RenderCache>,
    semaphore: Arc<Semaphore>,
    next_id: AtomicU64,
    jobs: Mutex<HashMap<String, JobEntry>>,
}

impl RenderJobQueue {
    /// Creates a new render job queue backed by `storage` and a bounded in-memory `RenderCache`.
    #[must_use]
    pub fn new(config: RenderServerConfig, storage: Arc<dyn ObjectStorage>) -> Arc<Self> {
        let _ = std::fs::create_dir_all(&config.work_dir);
        let permits = config.max_concurrent_jobs.max(1);
        Arc::new(Self {
            config,
            storage,
            cache: Arc::new(RenderCache::in_memory(64 * 1024 * 1024)),
            semaphore: Arc::new(Semaphore::new(permits)),
            next_id: AtomicU64::new(1),
            jobs: Mutex::new(HashMap::new()),
        })
    }

    #[must_use]
    pub fn api_token(&self) -> Option<&str> {
        self.config.api_token.as_deref()
    }

    /// Validates and enqueues a render job, spawning a bounded worker task.
    pub fn enqueue(
        self: &Arc<Self>,
        req: RenderJobRequest,
    ) -> Result<RenderJobRecord, JobQueueError> {
        if req.entry_path.trim().is_empty() {
            return Err(JobQueueError::InvalidRequest(
                "entry_path must not be empty.".into(),
            ));
        }
        let codec_str = req.codec.clone().unwrap_or_else(|| "apng".to_string());
        let codec = VideoExportCodec::parse(&codec_str)
            .map_err(|e| JobQueueError::InvalidRequest(e.to_string()))?;
        let frame_range = match req.frames.as_deref() {
            Some(f) => Some(
                FrameRangeSpec::parse(f)
                    .map_err(|e| JobQueueError::InvalidRequest(e.to_string()))?,
            ),
            None => None,
        };

        let seq = self.next_id.fetch_add(1, Ordering::Relaxed);
        let job_id = format!("job_{seq:06}");
        let (tx, _rx) = broadcast::channel(128);
        let cancel = Arc::new(AtomicBool::new(false));
        let record = RenderJobRecord {
            id: job_id.clone(),
            status: RenderJobStatus::Queued,
            composition_id: req.composition_id.clone(),
            codec: codec.as_str().to_string(),
            completed_frames: 0,
            total_frames: 0,
            progress_ratio: 0.0,
            output_sha256: None,
            uploaded_object: None,
            webhook_deliveries: Vec::new(),
            error: None,
        };

        {
            let mut map = self.jobs.lock().expect("job queue lock poisoned");
            map.insert(
                job_id.clone(),
                JobEntry {
                    record: record.clone(),
                    cancel: Arc::clone(&cancel),
                    tx: tx.clone(),
                },
            );
        }

        let queue = Arc::clone(self);
        let spawned_id = job_id.clone();
        tokio::spawn(async move {
            queue
                .run_job(spawned_id, req, codec, frame_range, cancel, tx)
                .await;
        });

        Ok(record)
    }

    /// Returns a snapshot of a job by ID.
    #[must_use]
    pub fn get_job(&self, id: &str) -> Option<RenderJobRecord> {
        self.jobs
            .lock()
            .expect("job queue lock poisoned")
            .get(id)
            .map(|e| e.record.clone())
    }

    /// Lists all jobs ordered by job ID.
    #[must_use]
    pub fn list_jobs(&self) -> Vec<RenderJobRecord> {
        let mut list: Vec<RenderJobRecord> = self
            .jobs
            .lock()
            .expect("job queue lock poisoned")
            .values()
            .map(|e| e.record.clone())
            .collect();
        list.sort_by(|a, b| a.id.cmp(&b.id));
        list
    }

    /// Requests cancellation of a queued or running job.
    pub fn cancel_job(&self, id: &str) -> Result<RenderJobRecord, JobQueueError> {
        let mut map = self.jobs.lock().expect("job queue lock poisoned");
        let entry = map
            .get_mut(id)
            .ok_or_else(|| JobQueueError::NotFound(id.to_string()))?;
        entry.cancel.store(true, Ordering::Relaxed);
        if !entry.record.status.is_terminal() {
            entry.record.status = RenderJobStatus::Cancelled;
            entry.record.error = Some("Cancelled by client request.".into());
            let _ = entry.tx.send(JobProgressEvent {
                job_id: entry.record.id.clone(),
                status: RenderJobStatus::Cancelled,
                completed_frames: entry.record.completed_frames,
                total_frames: entry.record.total_frames,
                progress_ratio: entry.record.progress_ratio,
                message: Some("Job cancelled".into()),
            });
        }
        Ok(entry.record.clone())
    }

    /// Subscribes to live progress events for a job, returning the current snapshot plus receiver.
    #[must_use]
    pub fn subscribe(
        &self,
        id: &str,
    ) -> Option<(RenderJobRecord, broadcast::Receiver<JobProgressEvent>)> {
        let map = self.jobs.lock().expect("job queue lock poisoned");
        map.get(id)
            .map(|entry| (entry.record.clone(), entry.tx.subscribe()))
    }

    async fn run_job(
        self: Arc<Self>,
        job_id: String,
        req: RenderJobRequest,
        codec: VideoExportCodec,
        frame_range: Option<FrameRangeSpec>,
        cancel: Arc<AtomicBool>,
        tx: broadcast::Sender<JobProgressEvent>,
    ) {
        let Ok(_permit) = self.semaphore.acquire().await else {
            return;
        };

        if cancel.load(Ordering::Relaxed) {
            self.finish_cancelled(&job_id, &req, &tx).await;
            return;
        }

        self.update_status(&job_id, RenderJobStatus::Running, None, &tx);

        let work_dir = self.config.work_dir.clone();
        let ext = codec_file_extension(codec);
        let local_out = work_dir.join(format!("{job_id}.{ext}"));
        let cache = Arc::clone(&self.cache);
        let cancel_clone = Arc::clone(&cancel);
        let tx_clone = tx.clone();
        let queue_for_progress = Arc::clone(&self);
        let jid_for_progress = job_id.clone();
        let req_clone = req.clone();
        let out_for_worker = local_out.clone();

        let render_res = tokio::task::spawn_blocking(move || {
            let bundle_opts = if req_clone.virtual_files.is_empty() {
                BundleOptions::from_entry_file(&req_clone.entry_path)?
            } else {
                BundleOptions::from_virtual_files(
                    req_clone.entry_path.clone(),
                    req_clone.virtual_files.clone(),
                )
            };
            let project = bundle(&bundle_opts)?;
            let selected = select_composition(
                &project,
                req_clone.composition_id.as_deref(),
                &req_clone.props,
            )?;

            let mut encode = StreamEncodeConfig::new(
                req_clone.width.unwrap_or(selected.width),
                req_clone.height.unwrap_or(selected.height),
                req_clone
                    .fps
                    .unwrap_or_else(|| selected.fps.round().max(1.0) as u32),
                selected.duration_in_frames,
                codec,
            );
            encode.frame_range = frame_range;
            encode.muted = req_clone.muted;
            if let Some(c) = req_clone.concurrency {
                encode.concurrency = c.max(1);
            }

            let media_res = render_media(
                &RenderMediaOptions {
                    project: &project,
                    composition: &selected,
                    output_path: &out_for_worker,
                    encode,
                    cache: Some(cache.as_ref()),
                    cancel: Some(&cancel_clone),
                },
                |progress| {
                    queue_for_progress.update_progress(
                        &jid_for_progress,
                        progress.completed_frames,
                        progress.total_frames,
                        progress.progress_ratio,
                        &tx_clone,
                    );
                },
            )?;
            Ok::<_, cut_sdk::SdkError>(media_res)
        })
        .await;

        match render_res {
            Ok(Ok(media_res)) => {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tokio::fs::remove_file(&local_out).await;
                    self.finish_cancelled(&job_id, &req, &tx).await;
                    return;
                }
                let primary_path = media_res
                    .report
                    .output_paths
                    .first()
                    .cloned()
                    .unwrap_or_else(|| local_out.clone());
                let bytes = match tokio::fs::read(&primary_path).await {
                    Ok(b) => b,
                    Err(e) => {
                        self.finish_failed(
                            &job_id,
                            &req,
                            format!("Failed to read output: {e}"),
                            &tx,
                        )
                        .await;
                        return;
                    }
                };
                let key = req
                    .output_key
                    .clone()
                    .unwrap_or_else(|| format!("renders/{job_id}.{ext}"));
                let content_type = codec_content_type(codec);
                let upload = match self.storage.put_object(&key, content_type, bytes).await {
                    Ok(u) => u,
                    Err(e) => {
                        let _ = tokio::fs::remove_file(&primary_path).await;
                        self.finish_failed(
                            &job_id,
                            &req,
                            format!("Object storage upload failed: {e}"),
                            &tx,
                        )
                        .await;
                        return;
                    }
                };
                let _ = tokio::fs::remove_file(&primary_path).await;

                {
                    let mut map = self.jobs.lock().expect("job queue lock poisoned");
                    if let Some(entry) = map.get_mut(&job_id) {
                        entry.record.status = RenderJobStatus::Completed;
                        entry.record.composition_id = Some(media_res.composition_id);
                        entry.record.completed_frames = media_res.report.frames_rendered;
                        entry.record.total_frames = media_res.report.frames_rendered;
                        entry.record.progress_ratio = 1.0;
                        entry.record.output_sha256 = Some(media_res.report.output_sha256.clone());
                        entry.record.uploaded_object = Some(upload.clone());
                    }
                }

                let _ = tx.send(JobProgressEvent {
                    job_id: job_id.clone(),
                    status: RenderJobStatus::Completed,
                    completed_frames: media_res.report.frames_rendered,
                    total_frames: media_res.report.frames_rendered,
                    progress_ratio: 1.0,
                    message: Some(format!("Uploaded to {}", upload.url)),
                });

                self.maybe_send_webhook(&job_id, &req, "render.completed")
                    .await;
            }
            Ok(Err(cut_sdk::SdkError::Media(cut_media::MediaError::Cancelled))) => {
                let _ = tokio::fs::remove_file(&local_out).await;
                self.finish_cancelled(&job_id, &req, &tx).await;
            }
            Ok(Err(err)) => {
                let _ = tokio::fs::remove_file(&local_out).await;
                self.finish_failed(&job_id, &req, err.to_string(), &tx)
                    .await;
            }
            Err(join_err) => {
                let _ = tokio::fs::remove_file(&local_out).await;
                self.finish_failed(
                    &job_id,
                    &req,
                    format!("Worker task failed: {join_err}"),
                    &tx,
                )
                .await;
            }
        }
    }

    fn update_status(
        &self,
        job_id: &str,
        status: RenderJobStatus,
        msg: Option<String>,
        tx: &broadcast::Sender<JobProgressEvent>,
    ) {
        let mut map = self.jobs.lock().expect("job queue lock poisoned");
        if let Some(entry) = map.get_mut(job_id) {
            entry.record.status = status;
            let _ = tx.send(JobProgressEvent {
                job_id: job_id.to_string(),
                status,
                completed_frames: entry.record.completed_frames,
                total_frames: entry.record.total_frames,
                progress_ratio: entry.record.progress_ratio,
                message: msg,
            });
        }
    }

    fn update_progress(
        &self,
        job_id: &str,
        completed_frames: u64,
        total_frames: u64,
        progress_ratio: f64,
        tx: &broadcast::Sender<JobProgressEvent>,
    ) {
        let mut map = self.jobs.lock().expect("job queue lock poisoned");
        if let Some(entry) = map.get_mut(job_id) {
            if entry.record.status.is_terminal() {
                return;
            }
            entry.record.completed_frames = completed_frames;
            entry.record.total_frames = total_frames;
            entry.record.progress_ratio = progress_ratio;
            let _ = tx.send(JobProgressEvent {
                job_id: job_id.to_string(),
                status: entry.record.status,
                completed_frames,
                total_frames,
                progress_ratio,
                message: None,
            });
        }
    }

    async fn finish_cancelled(
        &self,
        job_id: &str,
        req: &RenderJobRequest,
        tx: &broadcast::Sender<JobProgressEvent>,
    ) {
        {
            let mut map = self.jobs.lock().expect("job queue lock poisoned");
            if let Some(entry) = map.get_mut(job_id) {
                entry.record.status = RenderJobStatus::Cancelled;
                if entry.record.error.is_none() {
                    entry.record.error = Some("Render cancelled.".into());
                }
            }
        }
        let _ = tx.send(JobProgressEvent {
            job_id: job_id.to_string(),
            status: RenderJobStatus::Cancelled,
            completed_frames: 0,
            total_frames: 0,
            progress_ratio: 0.0,
            message: Some("Render cancelled".into()),
        });
        self.maybe_send_webhook(job_id, req, "render.cancelled")
            .await;
    }

    async fn finish_failed(
        &self,
        job_id: &str,
        req: &RenderJobRequest,
        err_msg: String,
        tx: &broadcast::Sender<JobProgressEvent>,
    ) {
        {
            let mut map = self.jobs.lock().expect("job queue lock poisoned");
            if let Some(entry) = map.get_mut(job_id) {
                entry.record.status = RenderJobStatus::Failed;
                entry.record.error = Some(err_msg.clone());
            }
        }
        let _ = tx.send(JobProgressEvent {
            job_id: job_id.to_string(),
            status: RenderJobStatus::Failed,
            completed_frames: 0,
            total_frames: 0,
            progress_ratio: 0.0,
            message: Some(err_msg),
        });
        self.maybe_send_webhook(job_id, req, "render.failed").await;
    }

    async fn maybe_send_webhook(&self, job_id: &str, req: &RenderJobRequest, event_name: &str) {
        let Some(ref url) = req.webhook_url else {
            return;
        };
        let snapshot = self.get_job(job_id);
        let payload = json!({
            "event": event_name,
            "job": snapshot,
        });
        let secret = req
            .webhook_secret
            .as_deref()
            .unwrap_or(&self.config.default_webhook_secret);
        let record = deliver_signed_webhook(
            url,
            event_name,
            secret,
            &payload,
            self.config.allow_loopback_webhooks,
        )
        .await;
        let mut map = self.jobs.lock().expect("job queue lock poisoned");
        if let Some(entry) = map.get_mut(job_id) {
            entry.record.webhook_deliveries.push(record);
        }
    }
}

fn codec_file_extension(codec: VideoExportCodec) -> &'static str {
    match codec {
        VideoExportCodec::H264 | VideoExportCodec::H265 | VideoExportCodec::Av1 => "mp4",
        VideoExportCodec::Vp9 => "webm",
        VideoExportCodec::ProRes422 | VideoExportCodec::ProRes4444 => "mov",
        VideoExportCodec::DnxHr => "mxf",
        VideoExportCodec::Gif => "gif",
        VideoExportCodec::Apng => "apng",
        VideoExportCodec::Webp => "webp",
        VideoExportCodec::PngSequence => "png",
        VideoExportCodec::JpegSequence => "jpg",
        VideoExportCodec::TiffSequence => "tiff",
        VideoExportCodec::ExrSequence => "exr",
        VideoExportCodec::AudioWav => "wav",
        VideoExportCodec::AudioMp3 => "mp3",
        VideoExportCodec::AudioAac => "m4a",
        VideoExportCodec::AudioFlac => "flac",
        VideoExportCodec::AudioOpus => "opus",
    }
}

fn codec_content_type(codec: VideoExportCodec) -> &'static str {
    match codec {
        VideoExportCodec::H264 | VideoExportCodec::H265 | VideoExportCodec::Av1 => "video/mp4",
        VideoExportCodec::Vp9 => "video/webm",
        VideoExportCodec::ProRes422 | VideoExportCodec::ProRes4444 => "video/quicktime",
        VideoExportCodec::DnxHr => "application/mxf",
        VideoExportCodec::Gif => "image/gif",
        VideoExportCodec::Apng | VideoExportCodec::PngSequence => "image/png",
        VideoExportCodec::Webp => "image/webp",
        VideoExportCodec::JpegSequence => "image/jpeg",
        VideoExportCodec::TiffSequence => "image/tiff",
        VideoExportCodec::ExrSequence => "image/x-exr",
        VideoExportCodec::AudioWav => "audio/wav",
        VideoExportCodec::AudioMp3 => "audio/mpeg",
        VideoExportCodec::AudioAac => "audio/mp4",
        VideoExportCodec::AudioFlac => "audio/flac",
        VideoExportCodec::AudioOpus => "audio/opus",
    }
}
