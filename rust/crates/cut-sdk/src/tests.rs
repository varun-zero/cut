use crate::{
    bundle, get_compositions, render_media, render_still, select_composition, BundleOptions,
    RenderMediaOptions, RenderStillOptions, SdkError,
};
use cut_media::{RenderCache, StillImageFormat, StreamEncodeConfig, VideoExportCodec};
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn sample_project_files() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert(
        "index.tsx".to_string(),
        r##"
        import { AbsoluteFill, Composition, Still, useCurrentFrame, interpolate } from "cut";

        const Banner = (props) => {
            const frame = useCurrentFrame();
            const opacity = interpolate(frame, [0, 5], [0.2, 1.0], { extrapolateRight: "clamp" });
            return (
                <AbsoluteFill style={{ backgroundColor: props.bg || "#141414", justifyContent: "center", alignItems: "center" }}>
                    <div style={{ width: 48, height: 24, backgroundColor: "#FF5A1F", opacity }} />
                </AbsoluteFill>
            );
        };

        export const Root = () => (
            <>
                <Composition
                    id="DemoBanner"
                    component={Banner}
                    durationInFrames={6}
                    fps={24}
                    width={64}
                    height={48}
                    defaultProps={{ bg: "#0B0B0B" }}
                />
                <Still
                    id="DemoThumb"
                    component={Banner}
                    width={64}
                    height={48}
                    defaultProps={{ bg: "#1C1C1C" }}
                />
            </>
        );
        "##
        .to_string(),
    );
    files
}

#[test]
fn sdk_bundle_discover_select_and_render_still_determinism() {
    let opts = BundleOptions::from_virtual_files("index.tsx", sample_project_files());
    let project = bundle(&opts).unwrap();

    let comps = get_compositions(&project, &json!({})).unwrap();
    assert_eq!(comps.len(), 2);
    assert_eq!(comps[0].id, "DemoBanner");
    assert_eq!(comps[1].id, "DemoThumb");
    assert!(comps[1].is_still);

    let selected =
        select_composition(&project, Some("DemoBanner"), &json!({ "bg": "#262626" })).unwrap();
    assert_eq!(selected.width, 64);
    assert_eq!(selected.height, 48);
    assert_eq!(selected.duration_in_frames, 6);
    assert_eq!(selected.props["bg"], json!("#262626"));

    let missing = select_composition(&project, Some("DoesNotExist"), &json!({})).unwrap_err();
    assert!(matches!(missing, SdkError::CompositionNotFound { .. }));

    let tmp = tempfile::tempdir().unwrap();
    let png_a = tmp.path().join("still_a.png");
    let png_b = tmp.path().join("still_b.png");
    let res_a = render_still(&RenderStillOptions {
        project: &project,
        composition: &selected,
        frame: 2,
        format: StillImageFormat::Png,
        output_path: &png_a,
        scale: 1.0,
    })
    .unwrap();
    let res_b = render_still(&RenderStillOptions {
        project: &project,
        composition: &selected,
        frame: 2,
        format: StillImageFormat::Png,
        output_path: &png_b,
        scale: 1.0,
    })
    .unwrap();
    assert_eq!(res_a.output_sha256, res_b.output_sha256);
    assert!(png_a.exists());
}

#[test]
fn sdk_render_media_parallel_determinism_cache_and_cancel() {
    let opts = BundleOptions::from_virtual_files("index.tsx", sample_project_files());
    let project = bundle(&opts).unwrap();
    let selected = select_composition(&project, Some("DemoBanner"), &json!({})).unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let cache = RenderCache::in_memory(4 * 1024 * 1024);

    let mut enc = StreamEncodeConfig::new(
        selected.width,
        selected.height,
        24,
        selected.duration_in_frames,
        VideoExportCodec::Apng,
    );
    enc.concurrency = 2;

    let out_a = tmp.path().join("banner_a.apng");
    let out_b = tmp.path().join("banner_b.apng");

    let mut progress_events = 0usize;
    let res_a = render_media(
        &RenderMediaOptions {
            project: &project,
            composition: &selected,
            output_path: &out_a,
            encode: enc.clone(),
            cache: Some(&cache),
            cancel: None,
        },
        |_| progress_events += 1,
    )
    .unwrap();
    assert_eq!(progress_events, 6);
    assert_eq!(res_a.report.frames_rendered, 6);
    assert_eq!(res_a.report.cache_misses, 6);

    let res_b = render_media(
        &RenderMediaOptions {
            project: &project,
            composition: &selected,
            output_path: &out_b,
            encode: enc.clone(),
            cache: Some(&cache),
            cancel: None,
        },
        |_| {},
    )
    .unwrap();
    assert_eq!(res_a.report.output_sha256, res_b.report.output_sha256);
    assert_eq!(res_b.report.cache_hits, 6);

    // Pre-cancelled render returns MediaError::Cancelled cleanly
    let cancel = Arc::new(AtomicBool::new(true));
    let cancelled = render_media(
        &RenderMediaOptions {
            project: &project,
            composition: &selected,
            output_path: &tmp.path().join("cancelled.apng"),
            encode: enc,
            cache: None,
            cancel: Some(&cancel),
        },
        |_| {},
    );
    assert!(matches!(
        cancelled,
        Err(SdkError::Media(cut_media::MediaError::Cancelled))
    ));
}

struct FlakyLocalWorker {
    inner: crate::LocalInProcessWorker,
    fail_chunk: usize,
    failures_remaining: std::sync::atomic::AtomicU32,
}

impl crate::DistributedWorker for FlakyLocalWorker {
    fn adapter_kind(&self) -> crate::DistributedAdapterKind {
        self.inner.adapter_kind()
    }

    fn worker_id(&self) -> &str {
        "flaky-local-worker"
    }

    fn build_invocation(&self, chunk: &crate::ChunkSpec) -> crate::WorkerInvocationSpec {
        self.inner.build_invocation(chunk)
    }

    fn execute_chunk(
        &self,
        chunk: &crate::ChunkSpec,
    ) -> Result<crate::ChunkRenderResult, crate::DistributedWorkerError> {
        if chunk.chunk_index == self.fail_chunk {
            let prev = self.failures_remaining.try_update(
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
                |cur| if cur > 0 { Some(cur - 1) } else { None },
            );
            if prev.is_ok() {
                return Err(crate::DistributedWorkerError::Retryable(
                    "Simulated transient worker timeout".to_string(),
                ));
            }
        }
        self.inner.execute_chunk(chunk)
    }
}

#[test]
fn sdk_distributed_chunk_stitch_matches_single_node_sha256_with_retries_and_cancel() {
    let opts = BundleOptions::from_virtual_files("index.tsx", sample_project_files());
    let project = Arc::new(bundle(&opts).unwrap());
    let selected = select_composition(&project, Some("DemoBanner"), &json!({})).unwrap();
    let tmp = tempfile::tempdir().unwrap();

    let mut enc = StreamEncodeConfig::new(
        selected.width,
        selected.height,
        24,
        selected.duration_in_frames,
        VideoExportCodec::Apng,
    );
    enc.concurrency = 2;

    // 1. Single-node baseline render
    let single_out = tmp.path().join("single.apng");
    let single_res = render_media(
        &RenderMediaOptions {
            project: &project,
            composition: &selected,
            output_path: &single_out,
            encode: enc.clone(),
            cache: None,
            cancel: None,
        },
        |_| {},
    )
    .unwrap();

    // 2. Multi-chunk distributed render with transient retryable failures on chunk 1
    let flaky = FlakyLocalWorker {
        inner: crate::LocalInProcessWorker::new(Arc::clone(&project), "local-0"),
        fail_chunk: 1,
        failures_remaining: std::sync::atomic::AtomicU32::new(2),
    };
    let mut dist_cfg = crate::DistributedRenderConfig {
        adapter: crate::DistributedAdapterKind::LocalInProcess,
        chunk_size: 2,
        max_parallel_chunks: 2,
        retry_policy: crate::RetryPolicy {
            max_attempts: 3,
            initial_backoff_ms: 10,
            backoff_multiplier: 2.0,
            max_backoff_ms: 100,
            sleep_on_retry: false,
        },
        ..crate::DistributedRenderConfig::default()
    };
    assert_eq!(dist_cfg.retry_policy.backoff_ms_for_attempt(1), 10);
    assert_eq!(dist_cfg.retry_policy.backoff_ms_for_attempt(2), 20);
    assert_eq!(dist_cfg.retry_policy.backoff_ms_for_attempt(6), 100);

    let dist_out = tmp.path().join("distributed.apng");
    let mut progress_events = Vec::new();
    let dist_res = crate::render_media_distributed(
        &crate::DistributedRenderOptions {
            project: &project,
            composition: &selected,
            output_path: &dist_out,
            encode: enc.clone(),
            distributed: dist_cfg.clone(),
            cache: None,
            cancel: None,
        },
        &flaky,
        |p| progress_events.push(p),
    )
    .unwrap();

    assert_eq!(dist_res.chunk_count, 3);
    assert_eq!(dist_res.total_retries, 2);
    assert_eq!(dist_res.total_attempts, 5);
    assert_eq!(progress_events.len(), 3);
    assert_eq!(
        dist_res.encode_report.output_sha256, single_res.report.output_sha256,
        "Distributed chunk+stitch output must be byte-identical to single-node render_media"
    );

    // 3. Retry exhaustion fails deterministically
    let always_fail = FlakyLocalWorker {
        inner: crate::LocalInProcessWorker::new(Arc::clone(&project), "local-fail"),
        fail_chunk: 0,
        failures_remaining: std::sync::atomic::AtomicU32::new(5),
    };
    dist_cfg.retry_policy.max_attempts = 2;
    let err = crate::render_media_distributed(
        &crate::DistributedRenderOptions {
            project: &project,
            composition: &selected,
            output_path: &tmp.path().join("exhausted.apng"),
            encode: enc.clone(),
            distributed: dist_cfg.clone(),
            cache: None,
            cancel: None,
        },
        &always_fail,
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(err, SdkError::InvalidArgument(msg) if msg.contains("exhausted 2 attempts")));

    // 4. Cancellation aborts immediately
    let cancel = Arc::new(AtomicBool::new(true));
    let cancelled = crate::render_media_distributed(
        &crate::DistributedRenderOptions {
            project: &project,
            composition: &selected,
            output_path: &tmp.path().join("cancelled.apng"),
            encode: enc,
            distributed: dist_cfg,
            cache: None,
            cancel: Some(&cancel),
        },
        &crate::LocalInProcessWorker::new(Arc::clone(&project), "local-cancel"),
        |_| {},
    );
    assert!(matches!(
        cancelled,
        Err(SdkError::Media(cut_media::MediaError::Cancelled))
    ));
}

#[test]
fn sdk_distributed_adapters_docker_lambda_cloud_run_vercel_and_cost_estimates() {
    let opts = BundleOptions::from_virtual_files("index.tsx", sample_project_files());
    let project = bundle(&opts).unwrap();
    let selected = select_composition(&project, Some("DemoBanner"), &json!({})).unwrap();
    let enc = StreamEncodeConfig::new(1920, 1080, 30, 300, VideoExportCodec::H264);

    for (adapter, target, region, expect_nonzero_cost) in [
        (
            crate::DistributedAdapterKind::Docker,
            "ghcr.io/cut-video/worker:0.1.0",
            "local",
            false,
        ),
        (
            crate::DistributedAdapterKind::AwsLambda,
            "cut-render-fn",
            "us-east-1",
            true,
        ),
        (
            crate::DistributedAdapterKind::CloudRun,
            "cut-worker",
            "us-central1",
            true,
        ),
        (
            crate::DistributedAdapterKind::VercelSandbox,
            "prj_cut_render",
            "iad1",
            true,
        ),
    ] {
        let cfg = crate::DistributedRenderConfig {
            adapter,
            chunk_size: 60,
            max_parallel_chunks: 5,
            worker_memory_mb: 4096,
            worker_vcpus: 2.0,
            region: region.to_string(),
            target: target.to_string(),
            estimated_ms_per_frame: 25.0,
            ..crate::DistributedRenderConfig::default()
        };
        let plan = crate::plan_distributed_render(&project, &selected, &enc, &cfg).unwrap();
        assert_eq!(plan.chunk_count, 5);
        assert_eq!(plan.invocations.len(), 5);
        assert_eq!(plan.cost_estimate.chunk_count, 5);
        assert_eq!(plan.cost_estimate.total_frames, 300);
        if expect_nonzero_cost {
            assert!(
                plan.cost_estimate.total_cost_usd > 0.0,
                "Expected nonzero cloud cost estimate for {adapter:?}"
            );
        } else {
            assert_eq!(plan.cost_estimate.total_cost_usd, 0.0);
        }

        let inv0 = &plan.invocations[0];
        match adapter {
            crate::DistributedAdapterKind::Docker => {
                assert_eq!(inv0.endpoint_or_command, "docker");
                assert!(inv0.args.iter().any(|a| a == "--memory"));
                assert!(inv0.args.iter().any(|a| a == "0-59"));
            }
            crate::DistributedAdapterKind::AwsLambda => {
                assert!(inv0
                    .endpoint_or_command
                    .contains("lambda.us-east-1.amazonaws.com"));
                let auth = inv0.headers.get("Authorization").unwrap();
                assert!(auth.starts_with("AWS4-HMAC-SHA256 Credential="));
                assert!(auth.contains("Signature="));
            }
            crate::DistributedAdapterKind::CloudRun => {
                assert!(inv0.endpoint_or_command.contains("a.run.app"));
                assert_eq!(
                    inv0.headers.get("X-Cloud-Run-Region").map(String::as_str),
                    Some("us-central1")
                );
            }
            crate::DistributedAdapterKind::VercelSandbox => {
                assert!(inv0
                    .endpoint_or_command
                    .contains("api.vercel.com/v1/sandboxes"));
                assert_eq!(
                    inv0.headers.get("X-Vercel-Region").map(String::as_str),
                    Some("iad1")
                );
            }
            crate::DistributedAdapterKind::LocalInProcess => unreachable!(),
        }
    }
}
