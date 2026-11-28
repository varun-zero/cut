#![forbid(unsafe_code)]

//! Self-hosted HTTP render server (`cut-server`) built on `axum` 0.8 + `tokio`.
//!
//! Endpoints:
//! - `GET /health`
//! - `POST /api/v1/jobs` — enqueue a deterministic render job
//! - `GET /api/v1/jobs` — list all jobs
//! - `GET /api/v1/jobs/{id}` — inspect job status, hashes, uploaded object, and webhook deliveries
//! - `POST /api/v1/jobs/{id}/cancel` — cancel a queued or running job
//! - `GET /api/v1/jobs/{id}/events` — Server-Sent Events (SSE) progress stream
//! - `GET /api/v1/jobs/{id}/ws` — WebSocket progress stream

pub mod crypto;
pub mod jobs;
pub mod storage;
pub mod webhook;

#[cfg(test)]
mod tests;

pub use crypto::{
    constant_time_eq, hmac_sha256_bytes, hmac_sha256_hex, sign_s3_put_v4, sign_webhook_payload,
    verify_webhook_signature, S3SigV4Headers, S3SigV4Params,
};
pub use jobs::{
    JobProgressEvent, JobQueueError, RenderJobQueue, RenderJobRecord, RenderJobRequest,
    RenderJobStatus, RenderServerConfig,
};
pub use storage::{
    validate_object_key, InMemoryMockS3Storage, LocalFsObjectStorage, ObjectStorage,
    S3HttpObjectStorage, StorageError, StorageFuture, UploadedObject,
};
pub use webhook::{
    deliver_signed_webhook, validate_webhook_url, ParsedWebhookUrl, WebhookDeliveryRecord,
    WebhookError,
};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::SinkExt;
use futures_util::StreamExt;
use serde_json::json;
use std::convert::Infallible;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio_stream::wrappers::BroadcastStream;

/// Builds the Axum 0.8 router for `cut-server`.
pub fn build_router(queue: Arc<RenderJobQueue>) -> Router {
    Router::new()
        .route("/health", get(health_handler))
        .route(
            "/api/v1/jobs",
            post(enqueue_job_handler).get(list_jobs_handler),
        )
        .route("/api/v1/jobs/{id}", get(get_job_handler))
        .route("/api/v1/jobs/{id}/cancel", post(cancel_job_handler))
        .route("/api/v1/jobs/{id}/events", get(sse_job_events_handler))
        .route("/api/v1/jobs/{id}/ws", get(ws_job_events_handler))
        .with_state(queue)
}

/// Runs the HTTP render server on `listener` until shutdown.
pub async fn serve(listener: TcpListener, queue: Arc<RenderJobQueue>) -> std::io::Result<()> {
    let app = build_router(queue);
    axum::serve(listener, app).await
}

fn check_bearer_auth(queue: &RenderJobQueue, headers: &HeaderMap) -> Result<(), Box<Response>> {
    let Some(expected) = queue.api_token() else {
        return Ok(());
    };
    let provided = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));
    match provided {
        Some(token) if constant_time_eq(token.as_bytes(), expected.as_bytes()) => Ok(()),
        _ => Err(Box::new(
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({
                    "ok": false,
                    "error": {
                        "code": "UNAUTHORIZED",
                        "message": "Missing or invalid Bearer API token.",
                        "fix_hint": "Send 'Authorization: Bearer <token>' matching the configured server token."
                    }
                })),
            )
                .into_response(),
        )),
    }
}

async fn health_handler() -> Json<serde_json::Value> {
    Json(json!({ "ok": true, "service": "cut-server" }))
}

async fn enqueue_job_handler(
    State(queue): State<Arc<RenderJobQueue>>,
    headers: HeaderMap,
    Json(req): Json<RenderJobRequest>,
) -> Response {
    if let Err(resp) = check_bearer_auth(&queue, &headers) {
        return *resp;
    }
    match queue.enqueue(req) {
        Ok(record) => (StatusCode::ACCEPTED, Json(record)).into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": {
                    "code": "INVALID_JOB_REQUEST",
                    "message": err.to_string(),
                    "fix_hint": "Supply a valid entry_path, supported codec, and valid frame range."
                }
            })),
        )
            .into_response(),
    }
}

async fn list_jobs_handler(
    State(queue): State<Arc<RenderJobQueue>>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = check_bearer_auth(&queue, &headers) {
        return *resp;
    }
    Json(json!({ "jobs": queue.list_jobs() })).into_response()
}

async fn get_job_handler(
    State(queue): State<Arc<RenderJobQueue>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if let Err(resp) = check_bearer_auth(&queue, &headers) {
        return *resp;
    }
    match queue.get_job(&id) {
        Some(job) => (StatusCode::OK, Json(job)).into_response(),
        None => not_found_response(&id),
    }
}

async fn cancel_job_handler(
    State(queue): State<Arc<RenderJobQueue>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if let Err(resp) = check_bearer_auth(&queue, &headers) {
        return *resp;
    }
    match queue.cancel_job(&id) {
        Ok(job) => (StatusCode::OK, Json(job)).into_response(),
        Err(JobQueueError::NotFound(_)) => not_found_response(&id),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

async fn sse_job_events_handler(
    State(queue): State<Arc<RenderJobQueue>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if let Err(resp) = check_bearer_auth(&queue, &headers) {
        return *resp;
    }
    let Some((snapshot, rx)) = queue.subscribe(&id) else {
        return not_found_response(&id);
    };

    let initial = JobProgressEvent {
        job_id: snapshot.id.clone(),
        status: snapshot.status,
        completed_frames: snapshot.completed_frames,
        total_frames: snapshot.total_frames,
        progress_ratio: snapshot.progress_ratio,
        message: snapshot.error.clone(),
    };
    let initial_terminal = snapshot.status.is_terminal();
    let initial_ev = Event::default()
        .event("progress")
        .data(serde_json::to_string(&initial).unwrap_or_default());

    if initial_terminal {
        let once = futures_util::stream::once(async move { Ok::<Event, Infallible>(initial_ev) });
        return Sse::new(once)
            .keep_alive(KeepAlive::default())
            .into_response();
    }

    let live = BroadcastStream::new(rx).filter_map(|res| async move {
        match res {
            Ok(ev) => {
                let data = serde_json::to_string(&ev).unwrap_or_default();
                Some(Ok::<Event, Infallible>(
                    Event::default().event("progress").data(data),
                ))
            }
            Err(_) => None,
        }
    });
    let combined =
        futures_util::stream::once(async move { Ok::<Event, Infallible>(initial_ev) }).chain(live);

    Sse::new(combined)
        .keep_alive(KeepAlive::default())
        .into_response()
}

async fn ws_job_events_handler(
    State(queue): State<Arc<RenderJobQueue>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    ws: WebSocketUpgrade,
) -> Response {
    if let Err(resp) = check_bearer_auth(&queue, &headers) {
        return *resp;
    }
    let Some((snapshot, rx)) = queue.subscribe(&id) else {
        return not_found_response(&id);
    };
    ws.on_upgrade(move |socket| handle_ws_stream(socket, snapshot, rx))
}

async fn handle_ws_stream(
    mut socket: WebSocket,
    snapshot: RenderJobRecord,
    mut rx: tokio::sync::broadcast::Receiver<JobProgressEvent>,
) {
    let initial = JobProgressEvent {
        job_id: snapshot.id.clone(),
        status: snapshot.status,
        completed_frames: snapshot.completed_frames,
        total_frames: snapshot.total_frames,
        progress_ratio: snapshot.progress_ratio,
        message: snapshot.error.clone(),
    };
    if let Ok(payload) = serde_json::to_string(&initial) {
        if socket.send(Message::Text(payload.into())).await.is_err() {
            return;
        }
    }
    if snapshot.status.is_terminal() {
        let _ = socket.close().await;
        return;
    }
    while let Ok(ev) = rx.recv().await {
        let terminal = ev.status.is_terminal();
        if let Ok(payload) = serde_json::to_string(&ev) {
            if socket.send(Message::Text(payload.into())).await.is_err() {
                break;
            }
        }
        if terminal {
            let _ = socket.close().await;
            break;
        }
    }
}

fn not_found_response(id: &str) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "ok": false,
            "error": {
                "code": "JOB_NOT_FOUND",
                "message": format!("Render job '{id}' was not found."),
                "fix_hint": "Call GET /api/v1/jobs to list active and completed job IDs."
            }
        })),
    )
        .into_response()
}
