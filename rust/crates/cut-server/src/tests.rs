use crate::{
    build_router, sign_s3_put_v4, validate_object_key, validate_webhook_url,
    verify_webhook_signature, InMemoryMockS3Storage, LocalFsObjectStorage, ObjectStorage,
    RenderJobQueue, RenderJobRecord, RenderJobRequest, RenderJobStatus, RenderServerConfig,
    S3SigV4Params,
};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tower::ServiceExt;

fn sample_virtual_tsx(frames: u64) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert(
        "index.tsx".to_string(),
        format!(
            r##"
            import {{ AbsoluteFill, Composition, useCurrentFrame }} from "cut";
            const Box = () => {{
                const f = useCurrentFrame();
                return (
                    <AbsoluteFill style={{{{ backgroundColor: "#141414" }}}}>
                        <div style={{{{ width: 16 + f, height: 16, backgroundColor: "#FF5A1F" }}}} />
                    </AbsoluteFill>
                );
            }};
            export const Root = () => (
                <Composition id="ServerComp" component={{Box}} durationInFrames={{{frames}}} fps={{24}} width={{32}} height={{24}} />
            );
            "##
        ),
    );
    files
}

#[tokio::test]
async fn server_http_job_lifecycle_mock_s3_and_signed_webhook() {
    // Spin up a local webhook receiver that captures the raw HTTP POST + HMAC signature.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hook_addr = listener.local_addr().unwrap();
    let hook_task = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            let n = sock.read(&mut tmp).await.unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            let text = String::from_utf8_lossy(&buf);
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let cl: usize = head
                    .lines()
                    .find_map(|l| {
                        let lower = l.to_ascii_lowercase();
                        lower
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse().ok())
                    })
                    .unwrap_or(0);
                if body.len() >= cl {
                    break;
                }
            }
        }
        let _ = sock
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await;
        String::from_utf8_lossy(&buf).into_owned()
    });

    let tmp_dir = tempfile::tempdir().unwrap();
    let storage = Arc::new(InMemoryMockS3Storage::new("cut-renders"));
    let mut cfg = RenderServerConfig::new(tmp_dir.path());
    cfg.allow_loopback_webhooks = true;
    let queue = RenderJobQueue::new(cfg, Arc::clone(&storage) as Arc<dyn ObjectStorage>);
    let app = build_router(Arc::clone(&queue));

    let webhook_secret = "test-hmac-secret-99";
    let job_req = RenderJobRequest {
        entry_path: "index.tsx".into(),
        virtual_files: sample_virtual_tsx(4),
        composition_id: Some("ServerComp".into()),
        props: json!({}),
        codec: Some("apng".into()),
        width: Some(32),
        height: Some(24),
        fps: Some(24),
        frames: None,
        concurrency: Some(2),
        muted: true,
        output_key: Some("jobs/server_comp.apng".into()),
        webhook_url: Some(format!("http://{hook_addr}/hook")),
        webhook_secret: Some(webhook_secret.into()),
    };

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/jobs")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&job_req).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let created: RenderJobRecord = serde_json::from_slice(&body).unwrap();
    let job_id = created.id.clone();

    // Poll GET /api/v1/jobs/{id} until completed and webhook delivered.
    let mut final_rec = created;
    for _ in 0..80 {
        let poll = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/v1/jobs/{job_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(poll.status(), StatusCode::OK);
        let poll_bytes = poll.into_body().collect().await.unwrap().to_bytes();
        final_rec = serde_json::from_slice(&poll_bytes).unwrap();
        if final_rec.status == RenderJobStatus::Completed
            && !final_rec.webhook_deliveries.is_empty()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    assert_eq!(final_rec.status, RenderJobStatus::Completed);
    assert_eq!(final_rec.completed_frames, 4);
    let uploaded = final_rec.uploaded_object.expect("uploaded object");
    assert_eq!(uploaded.key, "jobs/server_comp.apng");
    let (ctype, bytes) = storage
        .get("jobs/server_comp.apng")
        .expect("mock s3 object");
    assert_eq!(ctype, "image/png");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");

    // Verify signed webhook delivery & HMAC-SHA256 verification
    assert_eq!(final_rec.webhook_deliveries.len(), 1);
    assert!(final_rec.webhook_deliveries[0].delivered);
    let raw_http = tokio::time::timeout(Duration::from_secs(3), hook_task)
        .await
        .unwrap()
        .unwrap();
    let (head, hook_body) = raw_http.split_once("\r\n\r\n").unwrap();
    let sig_header = head
        .lines()
        .find_map(|l| l.strip_prefix("X-Cut-Signature-256: "))
        .expect("signature header");
    let ts_header: u64 = head
        .lines()
        .find_map(|l| l.strip_prefix("X-Cut-Timestamp: "))
        .expect("timestamp header")
        .trim()
        .parse()
        .unwrap();
    assert!(verify_webhook_signature(
        webhook_secret,
        ts_header,
        hook_body.as_bytes(),
        sig_header.trim()
    ));
    assert!(!verify_webhook_signature(
        "wrong-secret",
        ts_header,
        hook_body.as_bytes(),
        sig_header.trim()
    ));

    // SSE endpoint returns terminal progress snapshot cleanly
    let sse_resp = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/v1/jobs/{job_id}/events"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sse_resp.status(), StatusCode::OK);
    let sse_bytes = sse_resp.into_body().collect().await.unwrap().to_bytes();
    let sse_text = String::from_utf8_lossy(&sse_bytes);
    assert!(sse_text.contains("event: progress"));
    assert!(sse_text.contains("\"status\":\"completed\""));
}

#[tokio::test]
async fn server_cancellation_bearer_auth_ssrf_and_path_confinement() {
    let tmp_dir = tempfile::tempdir().unwrap();
    let storage = Arc::new(InMemoryMockS3Storage::new("cut-auth-test"));
    let mut cfg = RenderServerConfig::new(tmp_dir.path());
    cfg.api_token = Some("secret-bearer-token-42".into());
    cfg.max_concurrent_jobs = 1;
    let queue = RenderJobQueue::new(cfg, storage);
    let app = build_router(Arc::clone(&queue));

    // Missing auth returns 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/jobs")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // Valid Bearer token succeeds
    let auth_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/jobs")
                .header("authorization", "Bearer secret-bearer-token-42")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(auth_ok.status(), StatusCode::OK);

    // Enqueue and immediately cancel a job
    let req = RenderJobRequest {
        entry_path: "index.tsx".into(),
        virtual_files: sample_virtual_tsx(24),
        composition_id: Some("ServerComp".into()),
        props: json!({}),
        codec: Some("gif".into()),
        width: Some(32),
        height: Some(24),
        fps: Some(24),
        frames: None,
        concurrency: Some(1),
        muted: true,
        output_key: None,
        webhook_url: None,
        webhook_secret: None,
    };
    let created = queue.enqueue(req).unwrap();
    let cancel_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/jobs/{}/cancel", created.id))
                .header("authorization", "Bearer secret-bearer-token-42")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cancel_resp.status(), StatusCode::OK);
    let cbytes = cancel_resp.into_body().collect().await.unwrap().to_bytes();
    let cancelled: RenderJobRecord = serde_json::from_slice(&cbytes).unwrap();
    assert_eq!(cancelled.status, RenderJobStatus::Cancelled);

    // SSRF guard blocks loopback, private, and cloud metadata IPs by default
    assert!(validate_webhook_url("http://127.0.0.1:8080/hook", false).is_err());
    assert!(validate_webhook_url("http://169.254.169.254/latest/meta-data/", false).is_err());
    assert!(validate_webhook_url("http://localhost:3000/hook", false).is_err());
    assert!(validate_webhook_url("http://10.0.0.5/hook", false).is_err());
    assert!(validate_webhook_url("http://hooks.example.com/render", false).is_ok());

    // LocalFsObjectStorage path confinement rejects traversal keys
    assert!(validate_object_key("../escape.mp4").is_err());
    assert!(validate_object_key("/etc/passwd").is_err());
    assert!(validate_object_key("renders/ok_01.mp4").is_ok());
    let local_store =
        LocalFsObjectStorage::new(tmp_dir.path().join("bucket"), "local", "http://cdn.local")
            .unwrap();
    assert!(local_store
        .put_object("../bad.png", "image/png", vec![1, 2, 3])
        .await
        .is_err());
    let stored = local_store
        .put_object("renders/good.png", "image/png", vec![1, 2, 3])
        .await
        .unwrap();
    assert_eq!(stored.size_bytes, 3);

    // AWS SigV4 header format sanity check
    let sig = sign_s3_put_v4(&S3SigV4Params {
        access_key_id: "AKIAEXAMPLE",
        secret_access_key: "SECRETEXAMPLE",
        region: "us-east-1",
        host: "s3.example.com",
        canonical_uri: "/bucket/render.mp4",
        amz_date: "20261127T120000Z",
        date_stamp: "20261127",
        payload: b"hello",
    });
    assert!(sig
        .authorization
        .starts_with("AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE/20261127/us-east-1/s3/aws4_request"));
}
