use crate::{
    dispatch_json, BundleRegistry, BundleRequest, DistributedPlanRequest, RenderMediaRequest,
    RenderStillRequest,
};
use serde_json::json;
use std::collections::BTreeMap;

fn sample_tsx_files() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert(
        "index.tsx".to_string(),
        r##"
        import { AbsoluteFill, Composition, Still, useCurrentFrame, interpolate } from "cut";

        const Card = (props) => {
            const frame = useCurrentFrame();
            const opacity = interpolate(frame, [0, 3], [0.25, 1.0], { extrapolateRight: "clamp" });
            return (
                <AbsoluteFill style={{ backgroundColor: props.bg || "#0B0B0B", justifyContent: "center", alignItems: "center" }}>
                    <div style={{ width: 40, height: 20, backgroundColor: "#FF5A1F", opacity }} />
                </AbsoluteFill>
            );
        };

        export const Root = () => (
            <>
                <Composition
                    id="PromoCard"
                    component={Card}
                    durationInFrames={4}
                    fps={24}
                    width={64}
                    height={48}
                    defaultProps={{ bg: "#141414" }}
                />
                <Still
                    id="PromoStill"
                    component={Card}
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
fn bindings_bundle_discover_select_render_still_and_render_media_roundtrip() {
    let registry = BundleRegistry::new();
    let handle = registry
        .bundle(BundleRequest {
            entry_path: "index.tsx".to_string(),
            virtual_files: sample_tsx_files(),
        })
        .unwrap();
    assert!(handle.bundle_id.starts_with("bundle_"));
    assert_eq!(handle.fingerprint.len(), 64);

    let comps = registry.get_compositions(&handle.bundle_id, None).unwrap();
    assert_eq!(comps.len(), 2);
    assert_eq!(comps[0].id, "PromoCard");
    assert!(comps[1].is_still);

    let selected = registry
        .select_composition(
            &handle.bundle_id,
            Some("PromoCard"),
            Some(r##"{"bg":"#262626"}"##),
        )
        .unwrap();
    assert_eq!(selected.id, "PromoCard");
    assert_eq!(selected.width, 64);
    assert_eq!(selected.height, 48);
    assert!(selected.props_json.contains("#262626"));

    let tmp = tempfile::tempdir().unwrap();
    let still_path = tmp.path().join("frame1.png");
    let still = registry
        .render_still(RenderStillRequest {
            bundle_id: handle.bundle_id.clone(),
            composition_id: Some("PromoCard".to_string()),
            input_props_json: None,
            frame: 1,
            output_path: still_path.to_string_lossy().to_string(),
            image_format: Some("png".to_string()),
            scale: Some(1.0),
        })
        .unwrap();
    assert_eq!(still.width, 64);
    assert_eq!(still.height, 48);
    assert_eq!(still.output_sha256.len(), 64);
    assert!(still_path.exists());

    let media_path = tmp.path().join("promo.apng");
    let media = registry
        .render_media(RenderMediaRequest {
            bundle_id: handle.bundle_id.clone(),
            composition_id: Some("PromoCard".to_string()),
            input_props_json: None,
            output_path: media_path.to_string_lossy().to_string(),
            codec: Some("apng".to_string()),
            crf: None,
            concurrency: Some(2),
            scale: Some(1.0),
            muted: true,
        })
        .unwrap();
    assert_eq!(media.frames_rendered, 4);
    assert_eq!(media.codec, "apng");
    assert_eq!(media.output_sha256.len(), 64);
    assert!(media_path.exists());

    let plan = registry
        .plan_distributed_render(DistributedPlanRequest {
            bundle_id: handle.bundle_id.clone(),
            composition_id: Some("PromoCard".to_string()),
            input_props_json: None,
            adapter: "aws_lambda".to_string(),
            chunk_size: Some(2),
            max_parallel_chunks: Some(2),
            worker_memory_mb: Some(2048),
            worker_vcpus: Some(2.0),
            region: Some("us-east-1".to_string()),
            target: Some("cut-fn".to_string()),
            codec: Some("h264".to_string()),
        })
        .unwrap();
    assert_eq!(plan.chunk_count, 2);
    assert!(plan.cost_estimate.total_cost_usd > 0.0);

    assert!(registry.drop_bundle(&handle.bundle_id));
    assert!(!registry.drop_bundle(&handle.bundle_id));
}

#[test]
fn bindings_json_abi_dispatch_distributed_plan_and_structured_errors() {
    let registry = BundleRegistry::new();
    let files = sample_tsx_files();

    // camelCase & snake_case JSON dispatch
    let bundled = dispatch_json(
        &registry,
        "bundle",
        &serde_json::to_string(&json!({
            "entry_path": "index.tsx",
            "virtual_files": files,
        }))
        .unwrap(),
    );
    assert_eq!(bundled["ok"], json!(true));
    let bundle_id = bundled["result"]["bundle_id"].as_str().unwrap().to_string();

    let comps = dispatch_json(
        &registry,
        "getCompositions",
        &serde_json::to_string(&json!({ "bundleId": bundle_id })).unwrap(),
    );
    assert_eq!(comps["ok"], json!(true));
    assert_eq!(comps["result"].as_array().unwrap().len(), 2);

    let sel = dispatch_json(
        &registry,
        "select_composition",
        &serde_json::to_string(&json!({
            "bundle_id": bundle_id,
            "composition_id": "PromoCard"
        }))
        .unwrap(),
    );
    assert_eq!(sel["ok"], json!(true));
    assert_eq!(sel["result"]["id"], json!("PromoCard"));

    // Structured error codes with fix_hint
    let missing_bundle = dispatch_json(
        &registry,
        "getCompositions",
        r#"{"bundleId":"bundle_9999"}"#,
    );
    assert_eq!(missing_bundle["ok"], json!(false));
    assert_eq!(missing_bundle["error"]["code"], json!("BUNDLE_NOT_FOUND"));
    assert!(!missing_bundle["error"]["fix_hint"]
        .as_str()
        .unwrap()
        .is_empty());

    let missing_comp = dispatch_json(
        &registry,
        "selectComposition",
        &serde_json::to_string(&json!({
            "bundleId": bundle_id,
            "compositionId": "Nope"
        }))
        .unwrap(),
    );
    assert_eq!(missing_comp["ok"], json!(false));
    assert_eq!(
        missing_comp["error"]["code"],
        json!("COMPOSITION_NOT_FOUND")
    );

    let bad_props = dispatch_json(
        &registry,
        "selectComposition",
        &serde_json::to_string(&json!({
            "bundleId": bundle_id,
            "inputPropsJson": "{not-json"
        }))
        .unwrap(),
    );
    assert_eq!(bad_props["ok"], json!(false));
    assert_eq!(bad_props["error"]["code"], json!("INVALID_PROPS_JSON"));

    let bad_method = dispatch_json(&registry, "nonexistentMethod", "{}");
    assert_eq!(bad_method["ok"], json!(false));
    assert_eq!(bad_method["error"]["code"], json!("UNKNOWN_METHOD"));
}
