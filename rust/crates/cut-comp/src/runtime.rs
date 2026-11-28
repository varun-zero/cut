use crate::error::{CompError, DeterminismWarning, SourceLocation};
use crate::math::{
    interpolate_colors, measure_spring, random as deterministic_random, spring, Easing,
    SpringConfig,
};
use crate::scene::{AudioDirective, CompositionMeta, FrameEvaluation, SceneNode, VideoConfig};
use crate::schema::validate_props_against_schema;
use crate::stdlib;
use crate::transpile::{compile_module_bundle, resolve_import_key, ModuleBundle};
use boa_engine::property::Attribute;
use boa_engine::{
    js_string, Context, JsArgs, JsNativeError, JsResult, JsValue, NativeFunction, Source,
};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Configuration for sandboxed composition execution.
#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    pub default_delay_render_timeout_ms: u64,
    pub scale: f64,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            default_delay_render_timeout_ms: 5_000,
            scale: 1.0,
        }
    }
}

/// Compiled, sandboxed composition bundle evaluated deterministically in `boa_engine`.
#[derive(Debug, Clone)]
pub struct CompiledComposition {
    pub bundle: ModuleBundle,
    pub runtime_config: RuntimeConfig,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEvalEnvelope {
    ok: bool,
    #[serde(default)]
    root: Option<SceneNode>,
    #[serde(default)]
    config: Option<VideoConfig>,
    #[serde(default)]
    audio_directives: Vec<AudioDirective>,
    #[serde(default)]
    runtime_warnings: Vec<RawRuntimeWarning>,
    #[serde(default)]
    pending_delay: Option<PendingDelayHandle>,
    #[serde(default)]
    cancelled_reason: Option<String>,
    #[serde(default)]
    schema_validation: Option<RawSchemaValidation>,
    #[serde(default)]
    error: Option<RawJsError>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSchemaValidation {
    schema: serde_json::Value,
    props: serde_json::Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRuntimeWarning {
    code: String,
    message: String,
    #[serde(default)]
    file: String,
    #[serde(default)]
    line: u32,
    #[serde(default)]
    column: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PendingDelayHandle {
    handle: u64,
    label: String,
    timeout_ms: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawJsError {
    message: String,
    #[serde(default)]
    file: String,
    #[serde(default)]
    stack: String,
    #[serde(default)]
    line: u32,
    #[serde(default)]
    column: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawListEnvelope {
    ok: bool,
    #[serde(default)]
    compositions: Vec<CompositionMeta>,
    #[serde(default)]
    error: Option<RawJsError>,
}

impl CompiledComposition {
    /// Compiles a single TSX/TS/JSX/JS source string as `entry.tsx`.
    pub fn from_single_source(
        filename: &str,
        source: &str,
        runtime_config: RuntimeConfig,
    ) -> Result<Self, CompError> {
        let mut files = BTreeMap::new();
        files.insert(filename.to_string(), source.to_string());
        Self::from_virtual_files(filename, &files, None, runtime_config)
    }

    /// Compiles an entry module and all local relative dependencies from `virtual_files` and/or
    /// an optional filesystem `root_dir`.
    pub fn from_virtual_files(
        entry_path: &str,
        virtual_files: &BTreeMap<String, String>,
        root_dir: Option<&Path>,
        runtime_config: RuntimeConfig,
    ) -> Result<Self, CompError> {
        let bundle = compile_module_bundle(entry_path, virtual_files, root_dir)?;
        Ok(Self {
            bundle,
            runtime_config,
        })
    }

    /// Lists all compositions registered via `<Composition>` / `<Still>` (optionally grouped in
    /// `<Folder>`), including `calculateMetadata` overrides when present.
    pub fn list_compositions(
        &self,
        input_props: &serde_json::Value,
    ) -> Result<Vec<CompositionMeta>, CompError> {
        let mut ctx = self.create_sandbox_context()?;
        let props_json = serde_json::to_string(input_props).unwrap_or_else(|_| "{}".to_string());
        let call = format!(
            "JSON.stringify(__cutListCompositions({}, {}))",
            serde_json::to_string(&self.bundle.entry_path).unwrap_or_else(|_| "\"\"".to_string()),
            props_json
        );
        let raw = eval_to_string(&mut ctx, &call, &self.bundle)?;
        let env: RawListEnvelope = serde_json::from_str(&raw).map_err(|e| CompError::Runtime {
            location: SourceLocation {
                file: self.bundle.entry_path.clone(),
                line: 1,
                column: 1,
            },
            message: format!("Failed to parse composition list: {e}"),
        })?;
        if !env.ok {
            return Err(self.map_raw_js_error(env.error));
        }
        Ok(env.compositions)
    }

    /// Evaluates the composition for `(frame, input_props, config)` deterministically into a
    /// `FrameEvaluation` containing the `SceneNode` tree, resolved `VideoConfig`, active
    /// `AudioDirective`s, and static + runtime `DeterminismWarning`s.
    pub fn evaluate_frame(
        &self,
        composition_id: Option<&str>,
        frame: u64,
        input_props: &serde_json::Value,
        config_override: Option<&VideoConfig>,
    ) -> Result<FrameEvaluation, CompError> {
        let mut ctx = self.create_sandbox_context()?;
        let entry_lit =
            serde_json::to_string(&self.bundle.entry_path).unwrap_or_else(|_| "\"\"".to_string());
        let comp_id_lit = match composition_id {
            Some(id) => serde_json::to_string(id).unwrap_or_else(|_| "null".to_string()),
            None => "null".to_string(),
        };
        let props_json = serde_json::to_string(input_props).unwrap_or_else(|_| "{}".to_string());
        let cfg_json = match config_override {
            Some(cfg) => serde_json::to_string(cfg).unwrap_or_else(|_| "null".to_string()),
            None => "null".to_string(),
        };

        let call = format!(
            "JSON.stringify(__cutEvaluateFrame({entry_lit}, {comp_id_lit}, {frame}, {props_json}, {cfg_json}, {}, {}))",
            self.runtime_config.default_delay_render_timeout_ms,
            self.runtime_config.scale,
        );

        let raw = eval_to_string(&mut ctx, &call, &self.bundle)?;
        let env: RawEvalEnvelope = serde_json::from_str(&raw).map_err(|e| CompError::Runtime {
            location: SourceLocation {
                file: self.bundle.entry_path.clone(),
                line: 1,
                column: 1,
            },
            message: format!("Failed to deserialize scene graph: {e}"),
        })?;

        if let Some(reason) = env.cancelled_reason {
            return Err(CompError::RenderCancelled { reason });
        }

        if let Some(pending) = env.pending_delay {
            return Err(CompError::DelayRenderTimeout {
                handle: pending.handle,
                label: pending.label,
                timeout_ms: pending.timeout_ms,
            });
        }

        if let Some(ref sv) = env.schema_validation {
            validate_props_against_schema(&sv.props, &sv.schema)?;
        }

        if !env.ok {
            if let Some(ref err) = env.error {
                if let Some(missing_id) = err.message.strip_prefix("COMPOSITION_NOT_FOUND:") {
                    return Err(CompError::CompositionNotFound {
                        id: missing_id.to_string(),
                    });
                }
            }
            return Err(self.map_raw_js_error(env.error));
        }

        let mut warnings = self.bundle.warnings.clone();
        for rw in env.runtime_warnings {
            let loc = self.map_location(&rw.file, rw.line, rw.column);
            warnings.push(DeterminismWarning {
                location: loc,
                code: rw.code,
                message: rw.message,
            });
        }

        Ok(FrameEvaluation {
            frame,
            config: env.config.unwrap_or_default(),
            root: env.root.unwrap_or_default(),
            audio_directives: env.audio_directives,
            warnings,
        })
    }

    fn create_sandbox_context(&self) -> Result<Context, CompError> {
        let mut ctx = Context::default();

        register_native_math_bindings(&mut ctx).map_err(|e| CompError::Runtime {
            location: SourceLocation {
                file: "<runtime>".to_string(),
                line: 1,
                column: 1,
            },
            message: format!("Failed to register native math bindings: {e}"),
        })?;

        ctx.eval(Source::from_bytes(PRELUDE_JS.as_bytes()))
            .map_err(|e| CompError::Runtime {
                location: SourceLocation {
                    file: "<prelude>".to_string(),
                    line: 1,
                    column: 1,
                },
                message: format!("Prelude initialization failed: {e}"),
            })?;

        // Register all transpiled modules with precomputed relative import maps.
        for (mod_path, module) in &self.bundle.modules {
            let mut dep_map: BTreeMap<String, String> = BTreeMap::new();
            for spec in &module.imports {
                if let Some(resolved) = resolve_import_key(mod_path, spec, &self.bundle.modules) {
                    dep_map.insert(spec.clone(), resolved);
                }
            }
            let path_lit = serde_json::to_string(mod_path).unwrap_or_else(|_| "\"\"".to_string());
            let code_lit =
                serde_json::to_string(&module.js_code).unwrap_or_else(|_| "\"\"".to_string());
            let dep_lit = serde_json::to_string(&dep_map).unwrap_or_else(|_| "{}".to_string());
            let reg_script = format!("__cutRegisterModule({path_lit}, {code_lit}, {dep_lit});");
            ctx.eval(Source::from_bytes(reg_script.as_bytes()))
                .map_err(|e| CompError::Runtime {
                    location: SourceLocation {
                        file: mod_path.clone(),
                        line: 1,
                        column: 1,
                    },
                    message: format!("Failed to register module '{mod_path}': {e}"),
                })?;
        }

        Ok(ctx)
    }

    fn map_raw_js_error(&self, raw: Option<RawJsError>) -> CompError {
        let Some(err) = raw else {
            return CompError::Runtime {
                location: SourceLocation {
                    file: self.bundle.entry_path.clone(),
                    line: 1,
                    column: 1,
                },
                message: "Unknown composition runtime error.".to_string(),
            };
        };
        let (parsed_line, parsed_col) = if err.line > 0 {
            (err.line, err.column.max(1))
        } else {
            extract_line_col_from_stack(&err.stack).unwrap_or((1, 1))
        };
        let file = if err.file.is_empty() {
            self.bundle.entry_path.clone()
        } else {
            err.file
        };
        let location = self.map_location(&file, parsed_line, parsed_col);
        CompError::Runtime {
            location,
            message: err.message,
        }
    }

    fn map_location(&self, file: &str, gen_line: u32, gen_col: u32) -> SourceLocation {
        let key = if file.is_empty() {
            self.bundle.entry_path.as_str()
        } else {
            file
        };
        if let Some(module) = self.bundle.modules.get(key) {
            // `new Function(...)` in JS engines inserts 1-2 header lines above the body.
            let adjusted_line = gen_line.saturating_sub(2).max(1);
            module.source_map.lookup(adjusted_line, gen_col.max(1))
        } else {
            SourceLocation {
                file: key.to_string(),
                line: gen_line.max(1),
                column: gen_col.max(1),
            }
        }
    }
}

fn eval_to_string(
    ctx: &mut Context,
    code: &str,
    bundle: &ModuleBundle,
) -> Result<String, CompError> {
    let val = ctx
        .eval(Source::from_bytes(code.as_bytes()))
        .map_err(|e| CompError::Runtime {
            location: SourceLocation {
                file: bundle.entry_path.clone(),
                line: 1,
                column: 1,
            },
            message: e.to_string(),
        })?;
    val.to_string(ctx)
        .map(|s| s.to_std_string_escaped())
        .map_err(|e| CompError::Runtime {
            location: SourceLocation {
                file: bundle.entry_path.clone(),
                line: 1,
                column: 1,
            },
            message: e.to_string(),
        })
}

fn extract_line_col_from_stack(stack: &str) -> Option<(u32, u32)> {
    // Parse standard `file:line:col` or `<anonymous>:line:col` frames from JS stack strings.
    for line in stack.lines() {
        let trimmed = line.trim();
        let clean = trimmed.trim_end_matches(')');
        let mut parts = clean.rsplit(':');
        let col_str = parts.next()?;
        let line_str = parts.next()?;
        if let (Ok(l), Ok(c)) = (line_str.parse::<u32>(), col_str.parse::<u32>()) {
            if l > 0 {
                return Some((l, c.max(1)));
            }
        }
    }
    None
}

fn register_native_math_bindings(ctx: &mut Context) -> JsResult<()> {
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeRandom"),
        1,
        NativeFunction::from_fn_ptr(native_random),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeSpring"),
        8,
        NativeFunction::from_fn_ptr(native_spring),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeMeasureSpring"),
        6,
        NativeFunction::from_fn_ptr(native_measure_spring),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeInterpolateColors"),
        3,
        NativeFunction::from_fn_ptr(native_interpolate_colors),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeBezier"),
        5,
        NativeFunction::from_fn_ptr(native_bezier),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeMakeShape"),
        2,
        NativeFunction::from_fn_ptr(native_make_shape),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativePathOp"),
        2,
        NativeFunction::from_fn_ptr(native_path_op),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeNoise2D"),
        3,
        NativeFunction::from_fn_ptr(native_noise2d),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeNoise3D"),
        4,
        NativeFunction::from_fn_ptr(native_noise3d),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeNoise4D"),
        5,
        NativeFunction::from_fn_ptr(native_noise4d),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeLayoutOp"),
        2,
        NativeFunction::from_fn_ptr(native_layout_op),
    )?;
    ctx.register_global_builtin_callable(
        js_string!("__cutNativeCaptionsOp"),
        2,
        NativeFunction::from_fn_ptr(native_captions_op),
    )?;
    ctx.register_global_property(js_string!("__cutSandboxReady"), true, Attribute::READONLY)?;
    Ok(())
}

fn native_random(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let seed = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    Ok(JsValue::from(deterministic_random(&seed)))
}

fn native_spring(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let frame = args.get_or_undefined(0).to_number(ctx)?;
    let fps = args.get_or_undefined(1).to_number(ctx)?;
    let mass = args.get_or_undefined(2).to_number(ctx)?;
    let damping = args.get_or_undefined(3).to_number(ctx)?;
    let stiffness = args.get_or_undefined(4).to_number(ctx)?;
    let overshoot_clamping = args.get_or_undefined(5).to_boolean();
    let dur_val = args.get_or_undefined(6);
    let duration_in_frames = if dur_val.is_null_or_undefined() {
        None
    } else {
        Some(dur_val.to_number(ctx)?)
    };
    let delay = args.get_or_undefined(7).to_number(ctx)?;

    let cfg = SpringConfig {
        mass,
        damping,
        stiffness,
        overshoot_clamping,
    };
    Ok(JsValue::from(spring(
        frame,
        fps,
        cfg,
        duration_in_frames,
        delay,
    )))
}

fn native_measure_spring(
    _this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let fps = args.get_or_undefined(0).to_number(ctx)?;
    let mass = args.get_or_undefined(1).to_number(ctx)?;
    let damping = args.get_or_undefined(2).to_number(ctx)?;
    let stiffness = args.get_or_undefined(3).to_number(ctx)?;
    let overshoot_clamping = args.get_or_undefined(4).to_boolean();
    let threshold = args.get_or_undefined(5).to_number(ctx)?;

    let cfg = SpringConfig {
        mass,
        damping,
        stiffness,
        overshoot_clamping,
    };
    Ok(JsValue::from(measure_spring(fps, cfg, threshold) as f64))
}

fn native_interpolate_colors(
    _this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let input = args.get_or_undefined(0).to_number(ctx)?;
    let in_json = args
        .get_or_undefined(1)
        .to_string(ctx)?
        .to_std_string_escaped();
    let out_json = args
        .get_or_undefined(2)
        .to_string(ctx)?
        .to_std_string_escaped();

    let in_range: Vec<f64> = serde_json::from_str(&in_json)
        .map_err(|e| JsNativeError::typ().with_message(format!("Invalid inputRange: {e}")))?;
    let out_colors: Vec<String> = serde_json::from_str(&out_json)
        .map_err(|e| JsNativeError::typ().with_message(format!("Invalid outputRange: {e}")))?;

    let color = interpolate_colors(input, &in_range, &out_colors)
        .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
    Ok(JsValue::from(js_string!(color)))
}

fn native_bezier(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let x1 = args.get_or_undefined(0).to_number(ctx)?;
    let y1 = args.get_or_undefined(1).to_number(ctx)?;
    let x2 = args.get_or_undefined(2).to_number(ctx)?;
    let y2 = args.get_or_undefined(3).to_number(ctx)?;
    let t = args.get_or_undefined(4).to_number(ctx)?;
    Ok(JsValue::from(Easing::bezier(x1, y1, x2, y2).evaluate(t)))
}

fn native_make_shape(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let kind = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    let opts_str = args
        .get_or_undefined(1)
        .to_string(ctx)?
        .to_std_string_escaped();
    let opts: serde_json::Value = serde_json::from_str(&opts_str).unwrap_or(serde_json::json!({}));
    let f = |k: &str, def: f64| {
        opts.get(k)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(def)
    };
    let geom = match kind.as_str() {
        "circle" => stdlib::make_circle(f("radius", 50.0)),
        "ellipse" => stdlib::make_ellipse(f("rx", 60.0), f("ry", 40.0)),
        "rect" => stdlib::make_rect(f("width", 100.0), f("height", 80.0), f("cornerRadius", 0.0)),
        "triangle" => stdlib::make_triangle(
            f("length", 100.0),
            opts.get("direction")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("up"),
        ),
        "polygon" => {
            stdlib::make_polygon(f("points", 6.0).round().max(3.0) as u32, f("radius", 50.0))
        }
        "star" => stdlib::make_star(
            f("points", 5.0).round().max(3.0) as u32,
            f("innerRadius", 25.0),
            f("outerRadius", 50.0),
        ),
        "pie" => stdlib::make_pie(
            f("radius", 50.0),
            f("progress", 0.75),
            opts.get("closePath")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true),
        ),
        "arrow" => stdlib::make_arrow(f("width", 120.0), f("height", 60.0), f("headRatio", 0.4)),
        "heart" => stdlib::make_heart(f("height", 100.0)),
        other => {
            return Err(JsNativeError::typ()
                .with_message(format!("Unknown shape kind '{other}'."))
                .into());
        }
    };
    let json = serde_json::to_string(&geom).unwrap_or_else(|_| "{}".to_string());
    Ok(JsValue::from(js_string!(json)))
}

fn native_path_op(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let op = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    let payload_str = args
        .get_or_undefined(1)
        .to_string(ctx)?
        .to_std_string_escaped();
    let p: serde_json::Value = serde_json::from_str(&payload_str).unwrap_or(serde_json::json!({}));
    let s = |k: &str| p.get(k).and_then(serde_json::Value::as_str).unwrap_or("");
    let f = |k: &str, def: f64| p.get(k).and_then(serde_json::Value::as_f64).unwrap_or(def);

    let out_val = match op.as_str() {
        "parsePath" => {
            let insts = stdlib::parse_path(s("d"))
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::to_value(insts).unwrap_or(serde_json::Value::Null)
        }
        "serializeInstructions" => {
            let insts: Vec<stdlib::PathInstruction> = serde_json::from_value(
                p.get("instructions")
                    .cloned()
                    .unwrap_or(serde_json::json!([])),
            )
            .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
            serde_json::Value::String(stdlib::serialize_instructions(&insts))
        }
        "getLength" => {
            let len = stdlib::get_length(s("d"))
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::json!(len)
        }
        "getPointAtLength" => {
            let pt = stdlib::get_point_at_length(s("d"), f("distance", 0.0))
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::to_value(pt).unwrap_or(serde_json::Value::Null)
        }
        "getTangentAtLength" => {
            let tan = stdlib::get_tangent_at_length(s("d"), f("distance", 0.0))
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::to_value(tan).unwrap_or(serde_json::Value::Null)
        }
        "evolvePath" => {
            let ev = stdlib::evolve_path(f("progress", 1.0), s("d"))
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::to_value(ev).unwrap_or(serde_json::Value::Null)
        }
        "interpolatePath" => {
            let res = stdlib::interpolate_path(f("progress", 0.0), s("from"), s("to"))
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::Value::String(res)
        }
        "scalePath" => {
            let res = stdlib::scale_path(s("d"), f("sx", 1.0), f("sy", 1.0))
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::Value::String(res)
        }
        "translatePath" => {
            let res = stdlib::translate_path(s("d"), f("dx", 0.0), f("dy", 0.0))
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::Value::String(res)
        }
        "reversePath" => {
            let res = stdlib::reverse_path(s("d"))
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::Value::String(res)
        }
        "getBoundingBox" => {
            let bb = stdlib::get_bounding_box(s("d"))
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::to_value(bb).unwrap_or(serde_json::Value::Null)
        }
        other => {
            return Err(JsNativeError::typ()
                .with_message(format!("Unknown path operation '{other}'."))
                .into());
        }
    };
    let json = serde_json::to_string(&out_val).unwrap_or_else(|_| "null".to_string());
    Ok(JsValue::from(js_string!(json)))
}

fn native_noise2d(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let seed = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    let x = args.get_or_undefined(1).to_number(ctx)?;
    let y = args.get_or_undefined(2).to_number(ctx)?;
    Ok(JsValue::from(stdlib::noise2d(&seed, x, y)))
}

fn native_noise3d(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let seed = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    let x = args.get_or_undefined(1).to_number(ctx)?;
    let y = args.get_or_undefined(2).to_number(ctx)?;
    let z = args.get_or_undefined(3).to_number(ctx)?;
    Ok(JsValue::from(stdlib::noise3d(&seed, x, y, z)))
}

fn native_noise4d(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let seed = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    let x = args.get_or_undefined(1).to_number(ctx)?;
    let y = args.get_or_undefined(2).to_number(ctx)?;
    let z = args.get_or_undefined(3).to_number(ctx)?;
    let w = args.get_or_undefined(4).to_number(ctx)?;
    Ok(JsValue::from(stdlib::noise4d(&seed, x, y, z, w)))
}

fn native_layout_op(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let op = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    let payload_str = args
        .get_or_undefined(1)
        .to_string(ctx)?
        .to_std_string_escaped();
    let p: serde_json::Value = serde_json::from_str(&payload_str).unwrap_or(serde_json::json!({}));
    let text = p
        .get("text")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let f = |k: &str, def: f64| p.get(k).and_then(serde_json::Value::as_f64).unwrap_or(def);

    let out_val = match op.as_str() {
        "measureText" => {
            let m = stdlib::measure_text(
                text,
                f("fontSize", 24.0),
                f("letterSpacing", 0.0),
                f("lineHeight", 1.25),
            );
            serde_json::to_value(m).unwrap_or(serde_json::Value::Null)
        }
        "fitText" => {
            let r = stdlib::fit_text(text, f("withinWidth", 400.0), f("letterSpacing", 0.0));
            serde_json::to_value(r).unwrap_or(serde_json::Value::Null)
        }
        _ => serde_json::Value::Null,
    };
    let json = serde_json::to_string(&out_val).unwrap_or_else(|_| "null".to_string());
    Ok(JsValue::from(js_string!(json)))
}

fn native_captions_op(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let op = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    let payload_str = args
        .get_or_undefined(1)
        .to_string(ctx)?
        .to_std_string_escaped();
    let p: serde_json::Value = serde_json::from_str(&payload_str).unwrap_or(serde_json::json!({}));

    let out_val = match op.as_str() {
        "parseSrt" => {
            let inp = p
                .get("input")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let caps = stdlib::parse_srt(inp)
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::json!({ "captions": caps })
        }
        "serializeSrt" => {
            let caps: Vec<stdlib::CaptionEntry> =
                serde_json::from_value(p.get("captions").cloned().unwrap_or(serde_json::json!([])))
                    .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
            serde_json::Value::String(stdlib::serialize_srt(&caps))
        }
        "parseVtt" => {
            let inp = p
                .get("input")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let caps = stdlib::parse_vtt(inp)
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            serde_json::json!({ "captions": caps })
        }
        "serializeVtt" => {
            let caps: Vec<stdlib::CaptionEntry> =
                serde_json::from_value(p.get("captions").cloned().unwrap_or(serde_json::json!([])))
                    .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
            serde_json::Value::String(stdlib::serialize_vtt(&caps))
        }
        "createTikTokStyleCaptions" => {
            let caps: Vec<stdlib::CaptionEntry> =
                serde_json::from_value(p.get("captions").cloned().unwrap_or(serde_json::json!([])))
                    .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
            let window = p
                .get("combineTokensWithinMilliseconds")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(1200);
            let pages = stdlib::create_tiktok_style_captions(&caps, window);
            serde_json::json!({ "pages": pages })
        }
        other => {
            return Err(JsNativeError::typ()
                .with_message(format!("Unknown captions operation '{other}'."))
                .into());
        }
    };
    let json = serde_json::to_string(&out_val).unwrap_or_else(|_| "null".to_string());
    Ok(JsValue::from(js_string!(json)))
}

const PRELUDE_JS: &str = r###"
const __cutModules = Object.create(null);
const __cutModuleCache = Object.create(null);

const __cutState = {
  frame: 0,
  config: { id: "Main", width: 1920, height: 1080, fps: 30, durationInFrames: 150 },
  scale: 1.0,
  inputProps: {},
  compositions: [],
  audioDirectives: [],
  runtimeWarnings: [],
  delayHandles: Object.create(null),
  nextDelayHandle: 1,
  defaultDelayTimeoutMs: 5000,
  cancelledReason: null,
  currentModule: "",
  currentFolder: null,
  mathRandomCount: 0,
  collectingCompositions: false
};

// Sandbox non-deterministic globals with runtime warnings.
const __origDateNow = Date.now;
Date.now = function() {
  __cutState.runtimeWarnings.push({
    code: "NONDETERMINISTIC_DATE",
    message: "Date.now() called during frame evaluation; returning deterministic 0.",
    file: __cutState.currentModule,
    line: 1,
    column: 1
  });
  return 0;
};
Math.random = function() {
  __cutState.mathRandomCount += 1;
  __cutState.runtimeWarnings.push({
    code: "NONDETERMINISTIC_RANDOM",
    message: "Math.random() called during frame evaluation; use random(seed) instead.",
    file: __cutState.currentModule,
    line: 1,
    column: 1
  });
  return __cutNativeRandom("__sandbox_math_random_" + __cutState.mathRandomCount);
};
globalThis.fetch = function(url) {
  __cutState.runtimeWarnings.push({
    code: "UNSANDBOXED_FETCH",
    message: "Blocked unsandboxed fetch(" + String(url) + ") inside deterministic render.",
    file: __cutState.currentModule,
    line: 1,
    column: 1
  });
  throw new Error("Unsandboxed fetch() is blocked in deterministic cut-comp runtime.");
};

function __cutRegisterModule(path, code, depMap) {
  __cutModules[path] = { code, depMap };
}

function __cutCreateElement(type, props) {
  const rawChildren = [];
  for (let i = 2; i < arguments.length; i++) {
    rawChildren.push(arguments[i]);
  }
  const children = [];
  function pushChild(c) {
    if (c === null || c === undefined || typeof c === "boolean") return;
    if (Array.isArray(c)) {
      for (let j = 0; j < c.length; j++) pushChild(c[j]);
      return;
    }
    children.push(c);
  }
  pushChild(rawChildren);
  const p = props ? Object.assign({}, props) : {};
  if (children.length === 1) {
    p.children = children[0];
  } else if (children.length > 1) {
    p.children = children;
  }
  return { $$typeof: "cut.element", type, props: p, _children: children };
}

const __cutFragment = Symbol("cut.fragment");

// Clean-room Remotion-compatible hooks
function useCurrentFrame() {
  return __cutState.frame;
}
function useVideoConfig() {
  return Object.assign({}, __cutState.config);
}
function useCurrentScale() {
  return __cutState.scale;
}
function getInputProps() {
  return __cutState.inputProps;
}

// Render lifecycle handles
function delayRender(label, options) {
  const handle = __cutState.nextDelayHandle++;
  const timeoutMs = (options && typeof options.timeoutInMilliseconds === "number")
    ? options.timeoutInMilliseconds
    : __cutState.defaultDelayTimeoutMs;
  __cutState.delayHandles[handle] = {
    handle,
    label: label ? String(label) : "delayRender",
    timeoutMs: Math.max(0, Math.floor(timeoutMs))
  };
  return handle;
}
function continueRender(handle) {
  delete __cutState.delayHandles[handle];
}
function cancelRender(err) {
  __cutState.cancelledReason = (err && err.message) ? String(err.message) : String(err || "cancelled");
}

// Math & Easing API
const Easing = {
  linear: (t) => t,
  quad: (t) => t * t,
  cubic: (t) => t * t * t,
  quart: (t) => t * t * t * t,
  quint: (t) => t * t * t * t * t,
  sin: (t) => 1 - Math.cos((t * Math.PI) / 2),
  exp: (t) => (t <= 0 ? 0 : Math.pow(2, 10 * (t - 1))),
  circ: (t) => 1 - Math.sqrt(Math.max(0, 1 - t * t)),
  back: (s = 1.70158) => (t) => t * t * ((s + 1) * t - s),
  elastic: (bounciness = 1) => (t) => {
    if (t <= 0) return 0;
    if (t >= 1) return 1;
    const p = Math.max(0.05, bounciness) * Math.PI;
    return 1 - Math.pow(Math.cos((t * Math.PI) / 2), 3) * Math.cos(t * p);
  },
  bounce: (t) => {
    if (t < 1 / 2.75) return 7.5625 * t * t;
    if (t < 2 / 2.75) { const u = t - 1.5 / 2.75; return 7.5625 * u * u + 0.75; }
    if (t < 2.5 / 2.75) { const u = t - 2.25 / 2.75; return 7.5625 * u * u + 0.9375; }
    const u = t - 2.625 / 2.75;
    return 7.5625 * u * u + 0.984375;
  },
  bezier: (x1, y1, x2, y2) => (t) => __cutNativeBezier(x1, y1, x2, y2, t),
  in: (easing) => easing,
  out: (easing) => (t) => 1 - easing(1 - t),
  inOut: (easing) => (t) => (t < 0.5 ? easing(t * 2) / 2 : 1 - easing((1 - t) * 2) / 2)
};

function interpolate(input, inputRange, outputRange, options) {
  if (!Array.isArray(inputRange) || !Array.isArray(outputRange) || inputRange.length < 2 || inputRange.length !== outputRange.length) {
    throw new Error("interpolate requires matching inputRange and outputRange arrays of length >= 2.");
  }
  const opts = options || {};
  const left = opts.extrapolateLeft || "extend";
  const right = opts.extrapolateRight || "extend";
  const easing = typeof opts.easing === "function" ? opts.easing : null;

  if (input < inputRange[0]) {
    if (left === "clamp") return outputRange[0];
    if (left === "identity") return input;
  }
  if (input > inputRange[inputRange.length - 1]) {
    if (right === "clamp") return outputRange[outputRange.length - 1];
    if (right === "identity") return input;
  }

  let seg = 0;
  for (let i = 1; i < inputRange.length - 1; i++) {
    if (input >= inputRange[i]) seg = i;
  }
  const inMin = inputRange[seg];
  const inMax = inputRange[seg + 1];
  const outMin = outputRange[seg];
  const outMax = outputRange[seg + 1];
  if (Math.abs(inMax - inMin) < 1e-12) {
    return input <= inMin ? outMin : outMax;
  }
  let p = (input - inMin) / (inMax - inMin);
  if (easing && p >= 0 && p <= 1) {
    p = easing(p);
  }
  return outMin + p * (outMax - outMin);
}

function interpolateColors(input, inputRange, outputRange) {
  return __cutNativeInterpolateColors(input, JSON.stringify(inputRange), JSON.stringify(outputRange));
}

function spring(params) {
  const p = params || {};
  const frame = typeof p.frame === "number" ? p.frame : __cutState.frame;
  const fps = typeof p.fps === "number" ? p.fps : __cutState.config.fps;
  const cfg = p.config || {};
  const mass = typeof cfg.mass === "number" ? cfg.mass : 1;
  const damping = typeof cfg.damping === "number" ? cfg.damping : 10;
  const stiffness = typeof cfg.stiffness === "number" ? cfg.stiffness : 100;
  const overshootClamping = Boolean(cfg.overshootClamping);
  const dur = typeof p.durationInFrames === "number" ? p.durationInFrames : null;
  const delay = typeof p.delay === "number" ? p.delay : 0;
  const val = __cutNativeSpring(frame, fps, mass, damping, stiffness, overshootClamping, dur, delay);
  const from = typeof p.from === "number" ? p.from : 0;
  const to = typeof p.to === "number" ? p.to : 1;
  return from + val * (to - from);
}

function measureSpring(params) {
  const p = params || {};
  const fps = typeof p.fps === "number" ? p.fps : __cutState.config.fps;
  const cfg = p.config || {};
  const mass = typeof cfg.mass === "number" ? cfg.mass : 1;
  const damping = typeof cfg.damping === "number" ? cfg.damping : 10;
  const stiffness = typeof cfg.stiffness === "number" ? cfg.stiffness : 100;
  const overshootClamping = Boolean(cfg.overshootClamping);
  const threshold = typeof p.threshold === "number" ? p.threshold : 0.005;
  return __cutNativeMeasureSpring(fps, mass, damping, stiffness, overshootClamping, threshold);
}

function random(seed) {
  return __cutNativeRandom(String(seed));
}

function staticFile(path) {
  const clean = String(path || "").replace(/^\/+/, "");
  return "/static/" + clean;
}

// Core Remotion-compatible components
function AbsoluteFill(props) {
  const p = props || {};
  const merged = Object.assign({
    position: "absolute",
    top: 0,
    left: 0,
    right: 0,
    bottom: 0,
    width: "100%",
    height: "100%",
    display: "flex",
    flexDirection: "column"
  }, p.style || {});
  return __cutCreateElement("div", Object.assign({}, p, { style: merged }), p.children);
}

function Sequence(props) {
  return { $$typeof: "cut.sequence", props: props || {} };
}

function Series(props) {
  return { $$typeof: "cut.series", props: props || {} };
}
Series.Sequence = function SeriesSequence(props) {
  return { $$typeof: "cut.series_sequence", props: props || {} };
};

function Loop(props) {
  return { $$typeof: "cut.loop", props: props || {} };
}

function Freeze(props) {
  return { $$typeof: "cut.freeze", props: props || {} };
}

function Composition(props) {
  return { $$typeof: "cut.composition", props: props || {} };
}

function Still(props) {
  const p = Object.assign({}, props || {}, { durationInFrames: 1, fps: 1, _isStill: true });
  return { $$typeof: "cut.composition", props: p };
}

function Folder(props) {
  return { $$typeof: "cut.folder", props: props || {} };
}

function Img(props) {
  return { $$typeof: "cut.media", mediaKind: "img", props: props || {} };
}
function Video(props) {
  return { $$typeof: "cut.media", mediaKind: "video", props: props || {} };
}
function OffthreadVideo(props) {
  const p = Object.assign({}, props || {}, { _offthread: true });
  return { $$typeof: "cut.media", mediaKind: "video", props: p };
}
function Audio(props) {
  return { $$typeof: "cut.media", mediaKind: "audio", props: props || {} };
}
function Gif(props) {
  return { $$typeof: "cut.media", mediaKind: "gif", props: props || {} };
}
function Lottie(props) {
  return { $$typeof: "cut.media", mediaKind: "lottie", props: props || {} };
}

function Canvas(props) {
  return { $$typeof: "cut.canvas2d", props: props || {} };
}

function SvgPath(props) {
  return { $$typeof: "cut.svg_path", props: props || {} };
}

function LightLeak(props) {
  return { $$typeof: "cut.light_leak", props: props || {} };
}

function ThreeCanvas(props) {
  return { $$typeof: "cut.scene3d", props: props || {} };
}

function HtmlLayer(props) {
  return { $$typeof: "cut.html_layer", props: props || {} };
}

// ---------------------------------------------------------------------------
// Standard Libraries (@remotion/* & cut/* clean-room)
// ---------------------------------------------------------------------------

// 1. Transitions (@remotion/transitions)
function linearTiming(opts) {
  const o = opts || {};
  const dur = Math.max(1, typeof o.durationInFrames === "number" ? o.durationInFrames : 15);
  const easing = typeof o.easing === "function" ? o.easing : (t) => t;
  return {
    getDurationInFrames: () => dur,
    getProgress: ({ frame }) => easing(Math.max(0, Math.min(1, frame / dur)))
  };
}

function springTiming(opts) {
  const o = opts || {};
  const cfg = o.config || { mass: 1, damping: 14, stiffness: 120 };
  const dur = typeof o.durationInFrames === "number"
    ? Math.max(1, o.durationInFrames)
    : Math.max(1, measureSpring({ fps: __cutState.config.fps, config: cfg }));
  return {
    getDurationInFrames: () => dur,
    getProgress: ({ frame, fps }) => Math.max(0, Math.min(1, spring({ frame, fps: fps || __cutState.config.fps, config: cfg, durationInFrames: o.durationInFrames })))
  };
}

function fade(opts) {
  return { type: "fade", direction: null, options: opts || {} };
}
function slide(opts) {
  return { type: "slide", direction: (opts && opts.direction) || "from-right", options: opts || {} };
}
function wipe(opts) {
  return { type: "wipe", direction: (opts && opts.direction) || "from-left", options: opts || {} };
}
function flip(opts) {
  return { type: "flip", direction: (opts && opts.direction) || "from-left", options: opts || {} };
}
function clockWipe(opts) {
  return { type: "clockWipe", direction: null, options: opts || {} };
}
function iris(opts) {
  return { type: "iris", direction: null, options: opts || {} };
}
function cube(opts) {
  return { type: "cube", direction: (opts && opts.direction) || "from-right", options: opts || {} };
}

function TransitionSeries(props) {
  return { $$typeof: "cut.transition_series", props: props || {} };
}
TransitionSeries.Sequence = function TransitionSeriesSequence(props) {
  return { $$typeof: "cut.ts_sequence", props: props || {} };
};
TransitionSeries.Transition = function TransitionSeriesTransition(props) {
  return { $$typeof: "cut.ts_transition", props: props || {} };
};
TransitionSeries.Overlay = function TransitionSeriesOverlay(props) {
  return { $$typeof: "cut.ts_overlay", props: props || {} };
};

// 2. Shapes (@remotion/shapes)
function __cutShapeCall(kind, opts) {
  return JSON.parse(__cutNativeMakeShape(kind, JSON.stringify(opts || {})));
}
const makeCircle = (opts) => __cutShapeCall("circle", opts);
const makeEllipse = (opts) => __cutShapeCall("ellipse", opts);
const makeRect = (opts) => __cutShapeCall("rect", opts);
const makeTriangle = (opts) => __cutShapeCall("triangle", opts);
const makePolygon = (opts) => __cutShapeCall("polygon", opts);
const makeStar = (opts) => __cutShapeCall("star", opts);
const makePie = (opts) => __cutShapeCall("pie", opts);
const makeArrow = (opts) => __cutShapeCall("arrow", opts);
const makeHeart = (opts) => __cutShapeCall("heart", opts);

function __cutShapeComponent(kind, props) {
  const p = props || {};
  const geom = __cutShapeCall(kind, p);
  const baseStyle = Object.assign({ width: geom.width, height: geom.height }, p.style || {});
  return {
    $$typeof: "cut.svg_path",
    props: {
      path: geom.path,
      fill: p.fill !== undefined ? p.fill : "#ffffff",
      stroke: p.stroke || null,
      strokeWidth: p.strokeWidth || null,
      strokeDasharray: p.strokeDasharray || null,
      strokeDashoffset: p.strokeDashoffset || null,
      strokeLinecap: p.strokeLinecap || null,
      viewBoxWidth: geom.width,
      viewBoxHeight: geom.height,
      style: baseStyle,
      name: p.name || kind
    }
  };
}
const Circle = (p) => __cutShapeComponent("circle", p);
const Ellipse = (p) => __cutShapeComponent("ellipse", p);
const Rect = (p) => __cutShapeComponent("rect", p);
const Triangle = (p) => __cutShapeComponent("triangle", p);
const Polygon = (p) => __cutShapeComponent("polygon", p);
const Star = (p) => __cutShapeComponent("star", p);
const Pie = (p) => __cutShapeComponent("pie", p);
const Arrow = (p) => __cutShapeComponent("arrow", p);
const Heart = (p) => __cutShapeComponent("heart", p);

// 3. Paths (@remotion/paths)
const parsePath = (d) => JSON.parse(__cutNativePathOp("parsePath", JSON.stringify({ d })));
const serializeInstructions = (instructions) => JSON.parse(__cutNativePathOp("serializeInstructions", JSON.stringify({ instructions })));
const getLength = (d) => JSON.parse(__cutNativePathOp("getLength", JSON.stringify({ d })));
const getPointAtLength = (d, distance) => JSON.parse(__cutNativePathOp("getPointAtLength", JSON.stringify({ d, distance })));
const getTangentAtLength = (d, distance) => JSON.parse(__cutNativePathOp("getTangentAtLength", JSON.stringify({ d, distance })));
const evolvePath = (progress, d) => JSON.parse(__cutNativePathOp("evolvePath", JSON.stringify({ progress, d })));
const interpolatePath = (progress, from, to) => JSON.parse(__cutNativePathOp("interpolatePath", JSON.stringify({ progress, from, to })));
const scalePath = (d, sx, sy) => JSON.parse(__cutNativePathOp("scalePath", JSON.stringify({ d, sx, sy: sy === undefined ? sx : sy })));
const translatePath = (d, dx, dy) => JSON.parse(__cutNativePathOp("translatePath", JSON.stringify({ d, dx, dy })));
const reversePath = (d) => JSON.parse(__cutNativePathOp("reversePath", JSON.stringify({ d })));
const getBoundingBox = (d) => JSON.parse(__cutNativePathOp("getBoundingBox", JSON.stringify({ d })));
function warpPath(d, warpFn) {
  const insts = parsePath(d);
  const mapped = insts.map((inst) => {
    if (inst.type === "M" || inst.type === "L") {
      const pt = warpFn({ x: inst.x, y: inst.y });
      return { type: inst.type, x: pt.x, y: pt.y };
    }
    if (inst.type === "Q") {
      const cp = warpFn({ x: inst.cpx, y: inst.cpy });
      const pt = warpFn({ x: inst.x, y: inst.y });
      return { type: "Q", cpx: cp.x, cpy: cp.y, x: pt.x, y: pt.y };
    }
    if (inst.type === "C") {
      const c1 = warpFn({ x: inst.cp1x, y: inst.cp1y });
      const c2 = warpFn({ x: inst.cp2x, y: inst.cp2y });
      const pt = warpFn({ x: inst.x, y: inst.y });
      return { type: "C", cp1x: c1.x, cp1y: c1.y, cp2x: c2.x, cp2y: c2.y, x: pt.x, y: pt.y };
    }
    return inst;
  });
  return serializeInstructions(mapped);
}

// 4. Noise (@remotion/noise)
const noise2D = (seed, x, y) => __cutNativeNoise2D(String(seed), Number(x), Number(y));
const noise3D = (seed, x, y, z) => __cutNativeNoise3D(String(seed), Number(x), Number(y), Number(z));
const noise4D = (seed, x, y, z, w) => __cutNativeNoise4D(String(seed), Number(x), Number(y), Number(z), Number(w));

// 5. Motion Blur (@remotion/motion-blur)
function Trail(props) {
  return { $$typeof: "cut.trail", props: props || {} };
}
function CameraMotionBlur(props) {
  return { $$typeof: "cut.camera_motion_blur", props: props || {} };
}

// 6. Animation Utils (@remotion/animation-utils)
function makeTransform(parts) {
  if (!Array.isArray(parts)) return "";
  return parts.filter(Boolean).join(" ");
}
const translateX = (v) => `translateX(${typeof v === "number" ? v + "px" : v})`;
const translateY = (v) => `translateY(${typeof v === "number" ? v + "px" : v})`;
const translate = (x, y) => `translate(${typeof x === "number" ? x + "px" : x}, ${typeof y === "number" ? y + "px" : y})`;
const scale = (x, y) => (y === undefined ? `scale(${x})` : `scale(${x}, ${y})`);
const scaleX = (x) => `scaleX(${x})`;
const scaleY = (y) => `scaleY(${y})`;
const rotate = (deg) => `rotate(${typeof deg === "number" ? deg + "deg" : deg})`;
const skewX = (deg) => `skewX(${typeof deg === "number" ? deg + "deg" : deg})`;
const skewY = (deg) => `skewY(${typeof deg === "number" ? deg + "deg" : deg})`;

function interpolateStyles(progress, fromStyle, toStyle) {
  const p = Math.max(0, Math.min(1, Number(progress)));
  const a = fromStyle || {};
  const b = toStyle || {};
  const keys = Object.keys(Object.assign({}, a, b));
  const out = {};
  for (let i = 0; i < keys.length; i++) {
    const k = keys[i];
    const va = a[k];
    const vb = b[k];
    if (typeof va === "number" && typeof vb === "number") {
      out[k] = va + (vb - va) * p;
    } else if (typeof va === "string" && typeof vb === "string") {
      const isColor = k.toLowerCase().includes("color") || va.startsWith("#") || va.startsWith("rgb") || va.startsWith("hsl");
      if (isColor) {
        out[k] = interpolateColors(p, [0, 1], [va, vb]);
      } else {
        const na = parseFloat(va);
        const nb = parseFloat(vb);
        if (Number.isFinite(na) && Number.isFinite(nb) && va.endsWith("px") && vb.endsWith("px")) {
          out[k] = (na + (nb - na) * p).toFixed(3) + "px";
        } else {
          out[k] = p < 0.5 ? va : vb;
        }
      }
    } else {
      out[k] = p < 0.5 ? va : vb;
    }
  }
  return out;
}

// 7. Layout Utils (@remotion/layout-utils)
const measureText = (opts) => JSON.parse(__cutNativeLayoutOp("measureText", JSON.stringify(opts || {})));
const fitText = (opts) => JSON.parse(__cutNativeLayoutOp("fitText", JSON.stringify(opts || {})));
function fillTextBox(opts) {
  const o = opts || {};
  const maxBoxWidth = Number(o.maxBoxWidth || 400);
  const maxLines = Math.max(1, Number(o.maxLines || 2));
  let linesUsed = 1;
  let curW = 0;
  return {
    add({ text, fontSize }) {
      const m = measureText({ text: String(text || ""), fontSize: Number(fontSize || 24) });
      const space = curW > 0 ? Number(fontSize || 24) * 0.35 : 0;
      let newLine = false;
      if (curW + space + m.width <= maxBoxWidth) {
        curW += space + m.width;
      } else {
        linesUsed += 1;
        curW = m.width;
        newLine = true;
      }
      return { newLine, exceedsBox: linesUsed > maxLines, linesUsed };
    }
  };
}

// 8. Media Utils (@remotion/media-utils)
function visualizeAudio({ audioData, frame, fps, numberOfSamples, smoothing }) {
  const n = Math.max(4, Number(numberOfSamples || 16));
  const f = Number(frame || 0);
  const r = Math.max(1, Number(fps || 30));
  const vals = [];
  const samples = audioData && Array.isArray(audioData.channelWaveforms) && audioData.channelWaveforms[0]
    ? audioData.channelWaveforms[0]
    : null;
  for (let i = 0; i < n; i++) {
    if (samples && samples.length > 0) {
      const idx = Math.floor((f / r) * (audioData.sampleRate || 48000)) + i * 8;
      const v = Math.abs(samples[idx % samples.length] || 0);
      vals.push(Math.max(0, Math.min(1, v)));
    } else {
      const v = 0.5 + 0.5 * Math.sin(f * 0.25 + i * 0.7);
      vals.push(v * 0.85);
    }
  }
  if (smoothing && vals.length >= 3) {
    const copy = vals.slice();
    for (let i = 1; i < vals.length - 1; i++) {
      vals[i] = copy[i - 1] * 0.2 + copy[i] * 0.6 + copy[i + 1] * 0.2;
    }
  }
  return vals;
}
function getWaveformPortion({ audioData, startTimeInSeconds, durationInSeconds, numberOfSamples }) {
  const n = Math.max(1, Number(numberOfSamples || 32));
  const out = [];
  const ch = audioData && Array.isArray(audioData.channelWaveforms) && audioData.channelWaveforms[0]
    ? audioData.channelWaveforms[0]
    : null;
  const sr = (audioData && audioData.sampleRate) || 48000;
  const start = Math.floor((startTimeInSeconds || 0) * sr);
  const span = Math.max(1, Math.floor((durationInSeconds || 1) * sr));
  const step = Math.max(1, Math.floor(span / n));
  for (let i = 0; i < n; i++) {
    if (ch && ch.length > 0) {
      let peak = 0;
      for (let k = 0; k < step; k++) {
        const s = Math.abs(ch[(start + i * step + k) % ch.length] || 0);
        if (s > peak) peak = s;
      }
      out.push({ index: i, amplitude: Math.min(1, peak) });
    } else {
      out.push({ index: i, amplitude: 0.25 + 0.5 * Math.abs(Math.sin(i * 0.45)) });
    }
  }
  return out;
}
function getAudioData(src) {
  return { src: String(src || ""), sampleRate: 48000, numberOfChannels: 2, durationInSeconds: 1.0, channelWaveforms: [[], []] };
}
function getVideoMetadata(src) {
  return { src: String(src || ""), width: __cutState.config.width, height: __cutState.config.height, fps: __cutState.config.fps, durationInSeconds: __cutState.config.durationInFrames / Math.max(1, __cutState.config.fps) };
}

// 9. Captions (@remotion/captions)
const parseSrt = (arg) => {
  const input = typeof arg === "string" ? arg : (arg && arg.input);
  return JSON.parse(__cutNativeCaptionsOp("parseSrt", JSON.stringify({ input: String(input || "") })));
};
const serializeSrt = ({ captions }) => JSON.parse(__cutNativeCaptionsOp("serializeSrt", JSON.stringify({ captions: captions || [] })));
const parseVtt = (arg) => {
  const input = typeof arg === "string" ? arg : (arg && arg.input);
  return JSON.parse(__cutNativeCaptionsOp("parseVtt", JSON.stringify({ input: String(input || "") })));
};
const serializeVtt = ({ captions }) => JSON.parse(__cutNativeCaptionsOp("serializeVtt", JSON.stringify({ captions: captions || [] })));
const createTikTokStyleCaptions = (opts) => JSON.parse(__cutNativeCaptionsOp("createTikTokStyleCaptions", JSON.stringify(opts || {})));

// 10. Fonts (@remotion/google-fonts)
function loadFont(family) {
  const fam = typeof family === "string" && family.trim() ? family.trim() : "DejaVu Sans";
  return {
    fontFamily: fam,
    waitUntilDone: () => Promise.resolve({ fontFamily: fam })
  };
}

// 11. SFX (@remotion/sfx)
const __cutSfxExports = {
  whoosh: "sfx://whoosh",
  whip: "sfx://whip",
  pageTurn: "sfx://pageTurn",
  mouseClick: "sfx://mouseClick",
  shutter: "sfx://shutter",
  ding: "sfx://ding",
  uiSwitch: "sfx://uiSwitch"
};

const __cutRemotionExports = {
  AbsoluteFill,
  Sequence,
  Series,
  Loop,
  Freeze,
  Composition,
  Still,
  Folder,
  Img,
  Video,
  OffthreadVideo,
  Audio,
  Gif,
  Lottie,
  Canvas,
  SvgPath,
  LightLeak,
  ThreeCanvas,
  Scene3D: ThreeCanvas,
  HtmlLayer,
  staticFile,
  useCurrentFrame,
  useVideoConfig,
  useCurrentScale,
  getInputProps,
  interpolate,
  interpolateColors,
  spring,
  measureSpring,
  Easing,
  random,
  delayRender,
  continueRender,
  cancelRender,
  TransitionSeries,
  linearTiming,
  springTiming,
  fade,
  slide,
  wipe,
  flip,
  clockWipe,
  iris,
  cube
};

const __cutReactExports = {
  createElement: __cutCreateElement,
  Fragment: __cutFragment,
  useMemo: (fn) => fn(),
  useCallback: (fn) => fn,
  useState: (init) => [typeof init === "function" ? init() : init, () => {}],
  useEffect: () => {},
  useRef: (init) => ({ current: init })
};

const __cutTransitionsExports = { TransitionSeries, linearTiming, springTiming, fade, slide, wipe, flip, clockWipe, iris, cube };
const __cutShapesExports = { Circle, Ellipse, Rect, Triangle, Polygon, Star, Pie, Arrow, Heart, SvgPath, makeCircle, makeEllipse, makeRect, makeTriangle, makePolygon, makeStar, makePie, makeArrow, makeHeart };
const __cutPathsExports = { parsePath, serializeInstructions, getLength, getPointAtLength, getTangentAtLength, evolvePath, interpolatePath, scalePath, translatePath, reversePath, warpPath, getBoundingBox };
const __cutNoiseExports = { noise2D, noise3D, noise4D };
const __cutMotionBlurExports = { Trail, CameraMotionBlur };
const __cutAnimUtilsExports = { makeTransform, interpolateStyles, translateX, translateY, translate, scale, scaleX, scaleY, rotate, skewX, skewY };
const __cutLayoutUtilsExports = { measureText, fitText, fillTextBox };
const __cutMediaUtilsExports = { getAudioData, visualizeAudio, getWaveformPortion, getVideoMetadata };
const __cutCaptionsExports = { parseSrt, serializeSrt, parseVtt, serializeVtt, createTikTokStyleCaptions };
const __cutFontsExports = { loadFont };
const __cutThreeExports = { ThreeCanvas, Scene3D: ThreeCanvas };
const __cutLightLeaksExports = { LightLeak };

const __cutBuiltins = {
  "remotion": __cutRemotionExports,
  "cut": __cutRemotionExports,
  "react": __cutReactExports,
  "react/jsx-runtime": { jsx: __cutCreateElement, jsxs: __cutCreateElement, Fragment: __cutFragment },
  "@remotion/transitions": __cutTransitionsExports,
  "@remotion/transitions/fade": { fade },
  "@remotion/transitions/slide": { slide },
  "@remotion/transitions/wipe": { wipe },
  "@remotion/transitions/flip": { flip },
  "@remotion/transitions/clock-wipe": { clockWipe },
  "@remotion/transitions/iris": { iris },
  "@remotion/transitions/cube": { cube },
  "@remotion/shapes": __cutShapesExports,
  "@remotion/paths": __cutPathsExports,
  "@remotion/noise": __cutNoiseExports,
  "@remotion/motion-blur": __cutMotionBlurExports,
  "@remotion/animation-utils": __cutAnimUtilsExports,
  "@remotion/layout-utils": __cutLayoutUtilsExports,
  "@remotion/media-utils": __cutMediaUtilsExports,
  "@remotion/captions": __cutCaptionsExports,
  "@remotion/google-fonts": __cutFontsExports,
  "@remotion/three": __cutThreeExports,
  "@remotion/light-leaks": __cutLightLeaksExports,
  "@remotion/sfx": __cutSfxExports,
  "cut/transitions": __cutTransitionsExports,
  "cut/shapes": __cutShapesExports,
  "cut/paths": __cutPathsExports,
  "cut/noise": __cutNoiseExports,
  "cut/motion-blur": __cutMotionBlurExports,
  "cut/animation-utils": __cutAnimUtilsExports,
  "cut/layout-utils": __cutLayoutUtilsExports,
  "cut/media-utils": __cutMediaUtilsExports,
  "cut/captions": __cutCaptionsExports,
  "cut/fonts": __cutFontsExports,
  "cut/three": __cutThreeExports,
  "cut/light-leaks": __cutLightLeaksExports,
  "cut/sfx": __cutSfxExports
};

function __cutLoadModule(path) {
  if (__cutModuleCache[path]) return __cutModuleCache[path];
  const entry = __cutModules[path];
  if (!entry) {
    throw new Error("Module not found: " + path);
  }
  const exports = {};
  __cutModuleCache[path] = exports;
  const localRequire = function(spec) {
    if (__cutBuiltins[spec]) return __cutBuiltins[spec];
    const resolved = entry.depMap[spec];
    if (!resolved) {
      throw new Error("Cannot resolve module '" + spec + "' from '" + path + "'");
    }
    return __cutLoadModule(resolved);
  };
  const prevMod = __cutState.currentModule;
  __cutState.currentModule = path;
  try {
    const fn = new Function("exports", "__cutRequire", "__cutFilename", entry.code);
    fn(exports, localRequire, path);
  } catch (err) {
    if (!err.__cutFile) err.__cutFile = path;
    throw err;
  } finally {
    __cutState.currentModule = prevMod;
  }
  return exports;
}

function __cutResolveMediaFrame(props, localFrame) {
  const trimBefore = typeof props.trimBefore === "number" ? props.trimBefore : (typeof props.startFrom === "number" ? props.startFrom : 0);
  const trimAfter = typeof props.trimAfter === "number" ? props.trimAfter : (typeof props.endAt === "number" ? props.endAt : null);
  const playbackRate = typeof props.playbackRate === "number" ? props.playbackRate : 1.0;
  let mediaFrame = trimBefore + localFrame * playbackRate;
  if (trimAfter !== null && trimAfter > trimBefore) {
    const span = trimAfter - trimBefore;
    if (props.loop) {
      mediaFrame = trimBefore + (((mediaFrame - trimBefore) % span) + span) % span;
    } else if (mediaFrame > trimAfter) {
      mediaFrame = trimAfter;
    }
  }
  return mediaFrame;
}

function __cutNormalizeNode(el) {
  if (el === null || el === undefined || typeof el === "boolean") return [];
  if (typeof el === "string" || typeof el === "number") {
    return [{
      kind: "text",
      tag: null,
      name: null,
      style: {},
      text: String(el),
      media: null,
      canvasOps: [],
      canvasWidth: null,
      canvasHeight: null,
      children: []
    }];
  }
  if (Array.isArray(el)) {
    const out = [];
    for (let i = 0; i < el.length; i++) {
      const sub = __cutNormalizeNode(el[i]);
      for (let j = 0; j < sub.length; j++) out.push(sub[j]);
    }
    return out;
  }

  if (el.$$typeof === "cut.folder") {
    const prevFolder = __cutState.currentFolder;
    const name = el.props && el.props.name ? String(el.props.name) : null;
    __cutState.currentFolder = prevFolder && name ? (prevFolder + "/" + name) : (name || prevFolder);
    try {
      return __cutNormalizeNode(el.props ? el.props.children : null);
    } finally {
      __cutState.currentFolder = prevFolder;
    }
  }

  if (el.$$typeof === "cut.composition") {
    const p = el.props || {};
    let meta = {
      id: String(p.id || "Main"),
      width: typeof p.width === "number" ? p.width : 1920,
      height: typeof p.height === "number" ? p.height : 1080,
      fps: typeof p.fps === "number" ? p.fps : 30,
      durationInFrames: typeof p.durationInFrames === "number" ? p.durationInFrames : 150,
      defaultProps: p.defaultProps || {},
      schema: p.schema || null,
      folder: __cutState.currentFolder,
      isStill: Boolean(p._isStill),
      component: p.component
    };
    const mergedProps = Object.assign({}, meta.defaultProps, __cutState.inputProps || {});
    if (typeof p.calculateMetadata === "function") {
      const calc = p.calculateMetadata({ props: mergedProps, defaultProps: meta.defaultProps });
      if (calc && typeof calc === "object") {
        if (typeof calc.width === "number") meta.width = calc.width;
        if (typeof calc.height === "number") meta.height = calc.height;
        if (typeof calc.fps === "number") meta.fps = calc.fps;
        if (typeof calc.durationInFrames === "number") meta.durationInFrames = calc.durationInFrames;
        if (calc.props && typeof calc.props === "object") {
          meta.resolvedProps = calc.props;
        }
      }
    }
    if (!meta.resolvedProps) meta.resolvedProps = mergedProps;
    __cutState.compositions.push(meta);
    return [];
  }

  if (el.$$typeof === "cut.sequence") {
    const p = el.props || {};
    const from = typeof p.from === "number" ? p.from : 0;
    const duration = typeof p.durationInFrames === "number" ? p.durationInFrames : Infinity;
    const premountFor = typeof p.premountFor === "number" ? Math.max(0, p.premountFor) : 0;
    const postmountFor = typeof p.postmountFor === "number" ? Math.max(0, p.postmountFor) : 0;
    const parentFrame = __cutState.frame;
    const localFrame = parentFrame - from;

    const withinActive = localFrame >= 0 && localFrame < duration;
    const withinPre = localFrame < 0 && localFrame >= -premountFor;
    const withinPost = localFrame >= duration && localFrame < duration + postmountFor;
    if (!withinActive && !withinPre && !withinPost) {
      return [];
    }

    const prevFrame = __cutState.frame;
    __cutState.frame = localFrame;
    let renderedChildren = [];
    try {
      renderedChildren = __cutNormalizeNode(p.children);
    } finally {
      __cutState.frame = prevFrame;
    }

    if (p.layout === "none") {
      return renderedChildren;
    }
    const baseStyle = {
      position: "absolute",
      top: 0,
      left: 0,
      right: 0,
      bottom: 0,
      width: "100%",
      height: "100%",
      display: "flex",
      flexDirection: "column"
    };
    if (!withinActive) {
      baseStyle.opacity = 0;
    }
    return [{
      kind: "box",
      tag: "sequence",
      name: p.name ? String(p.name) : null,
      style: Object.assign(baseStyle, p.style || {}),
      text: null,
      media: null,
      canvasOps: [],
      canvasWidth: null,
      canvasHeight: null,
      children: renderedChildren
    }];
  }

  if (el.$$typeof === "cut.series") {
    const p = el.props || {};
    const rawKids = Array.isArray(p.children) ? p.children : (p.children ? [p.children] : []);
    const flatKids = [];
    function flatten(arr) {
      for (let i = 0; i < arr.length; i++) {
        const item = arr[i];
        if (!item) continue;
        if (Array.isArray(item)) flatten(item);
        else flatKids.push(item);
      }
    }
    flatten(rawKids);
    let cursor = 0;
    const out = [];
    for (let i = 0; i < flatKids.length; i++) {
      let item = flatKids[i];
      if (item && item.$$typeof === "cut.element" && typeof item.type === "function") {
        item = item.type(item.props || {});
      }
      if (!item || item.$$typeof !== "cut.series_sequence") continue;
      const sp = item.props || {};
      const offset = typeof sp.offset === "number" ? sp.offset : 0;
      const dur = typeof sp.durationInFrames === "number" ? sp.durationInFrames : Infinity;
      const start = cursor + offset;
      const seqEl = Sequence({
        from: start,
        durationInFrames: dur,
        name: sp.name,
        layout: sp.layout,
        premountFor: sp.premountFor,
        postmountFor: sp.postmountFor,
        style: sp.style,
        children: sp.children
      });
      const sub = __cutNormalizeNode(seqEl);
      for (let j = 0; j < sub.length; j++) out.push(sub[j]);
      if (Number.isFinite(dur)) {
        cursor = start + dur;
      }
    }
    return out;
  }

  if (el.$$typeof === "cut.loop") {
    const p = el.props || {};
    const dur = Math.max(1, typeof p.durationInFrames === "number" ? p.durationInFrames : 1);
    const times = typeof p.times === "number" ? p.times : Infinity;
    const parentFrame = __cutState.frame;
    if (parentFrame < 0 || parentFrame >= dur * times) {
      return [];
    }
    const prevFrame = __cutState.frame;
    __cutState.frame = parentFrame % dur;
    let renderedChildren = [];
    try {
      renderedChildren = __cutNormalizeNode(p.children);
    } finally {
      __cutState.frame = prevFrame;
    }
    if (p.layout === "none") {
      return renderedChildren;
    }
    return [{
      kind: "box",
      tag: "loop",
      name: p.name ? String(p.name) : null,
      style: Object.assign({
        position: "absolute",
        top: 0,
        left: 0,
        right: 0,
        bottom: 0,
        width: "100%",
        height: "100%",
        display: "flex",
        flexDirection: "column"
      }, p.style || {}),
      text: null,
      media: null,
      canvasOps: [],
      canvasWidth: null,
      canvasHeight: null,
      children: renderedChildren
    }];
  }

  if (el.$$typeof === "cut.freeze") {
    const p = el.props || {};
    const active = p.active !== false;
    const frozenFrame = typeof p.frame === "number" ? p.frame : 0;
    const prevFrame = __cutState.frame;
    if (active) {
      __cutState.frame = frozenFrame;
    }
    try {
      return __cutNormalizeNode(p.children);
    } finally {
      __cutState.frame = prevFrame;
    }
  }

  if (el.$$typeof === "cut.media") {
    const p = el.props || {};
    const localFrame = __cutState.frame;
    const mediaFrame = __cutResolveMediaFrame(p, localFrame);
    const vol = typeof p.volume === "function"
      ? Number(p.volume(localFrame))
      : (typeof p.volume === "number" ? p.volume : 1.0);
    const muted = Boolean(p.muted);
    const media = {
      src: p.src ? String(p.src) : "",
      trimBefore: typeof p.trimBefore === "number" ? Math.max(0, Math.floor(p.trimBefore)) : 0,
      trimAfter: typeof p.trimAfter === "number" ? Math.max(0, Math.floor(p.trimAfter)) : null,
      playbackRate: typeof p.playbackRate === "number" ? p.playbackRate : 1.0,
      volume: Number.isFinite(vol) ? vol : 1.0,
      muted,
      loopMedia: Boolean(p.loop),
      objectFit: p.objectFit ? String(p.objectFit) : (p.style && p.style.objectFit ? String(p.style.objectFit) : null),
      toneMapping: p.toneMapping ? String(p.toneMapping) : null,
      mediaFrame,
      lottieData: p.animationData || null,
      offthread: Boolean(p._offthread)
    };
    if (el.mediaKind === "audio" || el.mediaKind === "video") {
      __cutState.audioDirectives.push({
        src: media.src,
        mediaFrame: media.mediaFrame,
        playbackRate: media.playbackRate,
        volume: media.volume,
        muted: media.muted,
        loopMedia: media.loopMedia
      });
    }
    return [{
      kind: el.mediaKind,
      tag: el.mediaKind,
      name: p.name ? String(p.name) : null,
      style: p.style || {},
      text: null,
      media,
      canvasOps: [],
      canvasWidth: typeof p.width === "number" ? p.width : null,
      canvasHeight: typeof p.height === "number" ? p.height : null,
      children: []
    }];
  }

  if (el.$$typeof === "cut.canvas2d") {
    const p = el.props || {};
    const w = typeof p.width === "number" ? Math.max(1, Math.floor(p.width)) : 300;
    const h = typeof p.height === "number" ? Math.max(1, Math.floor(p.height)) : 150;
    const ops = [];
    const ctx2d = {
      _fillStyle: "#ffffff",
      _strokeStyle: "#ffffff",
      _lineWidth: 1,
      _globalAlpha: 1,
      set fillStyle(v) { this._fillStyle = String(v); ops.push({ op: "setFillStyle", color: String(v) }); },
      get fillStyle() { return this._fillStyle; },
      set strokeStyle(v) { this._strokeStyle = String(v); ops.push({ op: "setStrokeStyle", color: String(v) }); },
      get strokeStyle() { return this._strokeStyle; },
      set lineWidth(v) { this._lineWidth = Number(v); ops.push({ op: "setLineWidth", width: Number(v) }); },
      get lineWidth() { return this._lineWidth; },
      set globalAlpha(v) { this._globalAlpha = Number(v); ops.push({ op: "setGlobalAlpha", alpha: Number(v) }); },
      get globalAlpha() { return this._globalAlpha; },
      beginPath() { ops.push({ op: "beginPath" }); },
      closePath() { ops.push({ op: "closePath" }); },
      moveTo(x, y) { ops.push({ op: "moveTo", x: Number(x), y: Number(y) }); },
      lineTo(x, y) { ops.push({ op: "lineTo", x: Number(x), y: Number(y) }); },
      quadraticCurveTo(cpx, cpy, x, y) { ops.push({ op: "quadraticCurveTo", cpx: Number(cpx), cpy: Number(cpy), x: Number(x), y: Number(y) }); },
      bezierCurveTo(cp1x, cp1y, cp2x, cp2y, x, y) { ops.push({ op: "bezierCurveTo", cp1x: Number(cp1x), cp1y: Number(cp1y), cp2x: Number(cp2x), cp2y: Number(cp2y), x: Number(x), y: Number(y) }); },
      arc(x, y, radius, startAngle, endAngle, counterclockwise) {
        ops.push({ op: "arc", x: Number(x), y: Number(y), radius: Number(radius), startAngle: Number(startAngle), endAngle: Number(endAngle), counterclockwise: Boolean(counterclockwise) });
      },
      rect(x, y, width, height) { ops.push({ op: "rect", x: Number(x), y: Number(y), width: Number(width), height: Number(height) }); },
      fillRect(x, y, width, height) { ops.push({ op: "fillRect", x: Number(x), y: Number(y), width: Number(width), height: Number(height) }); },
      strokeRect(x, y, width, height) { ops.push({ op: "strokeRect", x: Number(x), y: Number(y), width: Number(width), height: Number(height) }); },
      fill() { ops.push({ op: "fill" }); },
      stroke() { ops.push({ op: "stroke" }); }
    };
    if (typeof p.draw === "function") {
      p.draw(ctx2d, { width: w, height: h, frame: __cutState.frame });
    }
    return [{
      kind: "canvas2d",
      tag: "canvas",
      name: p.name ? String(p.name) : null,
      style: p.style || {},
      text: null,
      media: null,
      canvasOps: ops,
      canvasWidth: w,
      canvasHeight: h,
      children: []
    }];
  }

  if (el.$$typeof === "cut.svg_path") {
    const p = el.props || {};
    return [{
      kind: "svg_path",
      tag: "svg",
      name: p.name ? String(p.name) : null,
      style: p.style || {},
      text: null,
      media: null,
      svgPath: {
        path: String(p.path || p.d || ""),
        fill: p.fill === undefined ? null : (p.fill === null ? null : String(p.fill)),
        stroke: p.stroke ? String(p.stroke) : null,
        strokeWidth: typeof p.strokeWidth === "number" ? p.strokeWidth : null,
        strokeDasharray: p.strokeDasharray ? String(p.strokeDasharray) : null,
        strokeDashoffset: typeof p.strokeDashoffset === "number" ? p.strokeDashoffset : null,
        strokeLinecap: p.strokeLinecap ? String(p.strokeLinecap) : null,
        viewBoxWidth: typeof p.viewBoxWidth === "number" ? p.viewBoxWidth : null,
        viewBoxHeight: typeof p.viewBoxHeight === "number" ? p.viewBoxHeight : null
      },
      canvasOps: [],
      canvasWidth: null,
      canvasHeight: null,
      children: []
    }];
  }

  if (el.$$typeof === "cut.light_leak") {
    const p = el.props || {};
    const dur = Math.max(1, typeof p.durationInFrames === "number" ? p.durationInFrames : __cutState.config.durationInFrames);
    const prog = typeof p.progress === "number" ? p.progress : (__cutState.frame / dur);
    return [{
      kind: "light_leak",
      tag: "light-leak",
      name: p.name ? String(p.name) : "LightLeak",
      style: Object.assign({
        position: "absolute",
        top: 0,
        left: 0,
        right: 0,
        bottom: 0,
        width: "100%",
        height: "100%"
      }, p.style || {}),
      text: null,
      media: null,
      lightLeak: {
        seed: typeof p.seed === "number" ? Math.max(0, Math.floor(p.seed)) : 1,
        hueShift: typeof p.hueShift === "number" ? p.hueShift : 0,
        progress: prog,
        intensity: typeof p.intensity === "number" ? p.intensity : 1.0
      },
      canvasOps: [],
      canvasWidth: null,
      canvasHeight: null,
      children: []
    }];
  }

  if (el.$$typeof === "cut.scene3d") {
    const p = el.props || {};
    const rawCam = p.camera || {};
    const cam = {
      position: Array.isArray(rawCam.position) ? rawCam.position : [0, 1.5, 4.5],
      target: Array.isArray(rawCam.target) ? rawCam.target : [0, 0, 0],
      up: Array.isArray(rawCam.up) ? rawCam.up : [0, 1, 0],
      fovDeg: typeof rawCam.fovDeg === "number" ? rawCam.fovDeg : (typeof rawCam.fov === "number" ? rawCam.fov : 45)
    };
    const meshes = Array.isArray(p.meshes) ? p.meshes.map((m) => Object.assign({}, m, {
      kind: m && (m.kind || m.primitive) ? String(m.kind || m.primitive) : "box"
    })) : [];
    return [{
      kind: "scene3d",
      tag: "scene3d",
      name: p.name ? String(p.name) : "Scene3D",
      style: Object.assign({
        width: typeof p.width === "number" ? p.width : "100%",
        height: typeof p.height === "number" ? p.height : "100%"
      }, p.style || {}),
      text: null,
      media: null,
      scene3d: {
        camera: cam,
        lights: Array.isArray(p.lights) ? p.lights : [],
        meshes,
        background: p.background ? String(p.background) : null
      },
      canvasOps: [],
      canvasWidth: null,
      canvasHeight: null,
      children: []
    }];
  }

  if (el.$$typeof === "cut.html_layer") {
    const p = el.props || {};
    return [{
      kind: "html_layer",
      tag: "html-layer",
      name: p.name ? String(p.name) : "HtmlLayer",
      style: Object.assign({ width: "100%", height: "100%" }, p.style || {}),
      text: null,
      media: null,
      htmlLayer: {
        html: String(p.html || ""),
        css: p.css ? String(p.css) : null
      },
      canvasOps: [],
      canvasWidth: null,
      canvasHeight: null,
      children: []
    }];
  }

  if (el.$$typeof === "cut.trail") {
    const p = el.props || {};
    const layers = Math.max(1, Math.min(16, Math.floor(typeof p.layers === "number" ? p.layers : 5)));
    const lag = typeof p.lagInFrames === "number" ? p.lagInFrames : 1;
    const trailOpacity = typeof p.trailOpacity === "number" ? p.trailOpacity : 0.7;
    const parentFrame = __cutState.frame;
    const out = [];
    for (let i = layers - 1; i >= 0; i--) {
      const f = Math.max(0, parentFrame - i * lag);
      const layerOpacity = i === 0 ? 1.0 : Math.pow(trailOpacity, i);
      const prevFrame = __cutState.frame;
      __cutState.frame = f;
      let kids = [];
      try {
        kids = __cutNormalizeNode(p.children);
      } finally {
        __cutState.frame = prevFrame;
      }
      out.push({
        kind: "box",
        tag: "trail-layer",
        name: "trail_" + i,
        style: {
          position: "absolute",
          top: 0,
          left: 0,
          right: 0,
          bottom: 0,
          width: "100%",
          height: "100%",
          display: "flex",
          flexDirection: "column",
          opacity: layerOpacity
        },
        text: null,
        media: null,
        canvasOps: [],
        canvasWidth: null,
        canvasHeight: null,
        children: kids
      });
    }
    return out;
  }

  if (el.$$typeof === "cut.camera_motion_blur") {
    const p = el.props || {};
    const samples = Math.max(1, Math.min(12, Math.floor(typeof p.samples === "number" ? p.samples : 4)));
    const shutterAngle = typeof p.shutterAngle === "number" ? p.shutterAngle : 180;
    const span = Math.max(0.05, shutterAngle / 360.0);
    const parentFrame = __cutState.frame;
    const out = [];
    for (let i = 0; i < samples; i++) {
      const offset = samples === 1 ? 0 : (i / (samples - 1) - 0.5) * span;
      const prevFrame = __cutState.frame;
      __cutState.frame = Math.max(0, parentFrame + offset);
      let kids = [];
      try {
        kids = __cutNormalizeNode(p.children);
      } finally {
        __cutState.frame = prevFrame;
      }
      out.push({
        kind: "box",
        tag: "motion-blur-sample",
        name: "mb_" + i,
        style: {
          position: "absolute",
          top: 0,
          left: 0,
          right: 0,
          bottom: 0,
          width: "100%",
          height: "100%",
          display: "flex",
          flexDirection: "column",
          opacity: 1.0 / (i + 1)
        },
        text: null,
        media: null,
        canvasOps: [],
        canvasWidth: null,
        canvasHeight: null,
        children: kids
      });
    }
    return out;
  }

  if (el.$$typeof === "cut.transition_series") {
    const p = el.props || {};
    const rawKids = Array.isArray(p.children) ? p.children : (p.children ? [p.children] : []);
    const items = [];
    function pushItem(x) {
      if (!x) return;
      if (Array.isArray(x)) {
        for (let i = 0; i < x.length; i++) pushItem(x[i]);
        return;
      }
      if (x.$$typeof === "cut.element" && typeof x.type === "function") {
        items.push(x.type(x.props || {}));
      } else {
        items.push(x);
      }
    }
    pushItem(rawKids);

    // Build timeline intervals for sequences and overlapping transitions/overlays.
    const seqs = [];
    const transitions = [];
    const overlays = [];
    let cursor = 0;
    for (let i = 0; i < items.length; i++) {
      const it = items[i];
      if (!it) continue;
      if (it.$$typeof === "cut.ts_sequence") {
        const sp = it.props || {};
        const dur = Math.max(1, typeof sp.durationInFrames === "number" ? sp.durationInFrames : 30);
        const offset = typeof sp.offset === "number" ? sp.offset : 0;
        const start = cursor + offset;
        seqs.push({ start, dur, props: sp });
        cursor = start + dur;
      } else if (it.$$typeof === "cut.ts_transition") {
        const tp = it.props || {};
        const timing = tp.timing || linearTiming({ durationInFrames: 15 });
        const tdur = Math.max(1, typeof timing.getDurationInFrames === "function" ? timing.getDurationInFrames() : 15);
        const tstart = Math.max(0, cursor - tdur);
        transitions.push({
          fromSeqIdx: seqs.length - 1,
          toSeqIdx: seqs.length,
          start: tstart,
          dur: tdur,
          timing,
          presentation: tp.presentation || fade()
        });
        cursor = tstart;
      } else if (it.$$typeof === "cut.ts_overlay") {
        const op = it.props || {};
        const odur = Math.max(1, typeof op.durationInFrames === "number" ? op.durationInFrames : 15);
        const ostart = Math.max(0, cursor - Math.floor(odur / 2));
        overlays.push({ start: ostart, dur: odur, props: op });
      }
    }

    const parentFrame = __cutState.frame;
    const out = [];
    for (let idx = 0; idx < seqs.length; idx++) {
      const sq = seqs[idx];
      const localFrame = parentFrame - sq.start;
      if (localFrame < 0 || localFrame >= sq.dur) continue;

      const prevFrame = __cutState.frame;
      __cutState.frame = localFrame;
      let kids = [];
      try {
        kids = __cutNormalizeNode(sq.props.children);
      } finally {
        __cutState.frame = prevFrame;
      }

      // Check if this sequence is currently entering or exiting a Transition
      let activeTrans = null;
      let phase = "";
      for (let t = 0; t < transitions.length; t++) {
        const tr = transitions[t];
        if (parentFrame >= tr.start && parentFrame < tr.start + tr.dur) {
          if (tr.fromSeqIdx === idx) {
            activeTrans = tr;
            phase = "exiting";
            break;
          }
          if (tr.toSeqIdx === idx) {
            activeTrans = tr;
            phase = "entering";
            break;
          }
        }
      }

      if (activeTrans) {
        const tf = parentFrame - activeTrans.start;
        const prog = typeof activeTrans.timing.getProgress === "function"
          ? activeTrans.timing.getProgress({ frame: tf, fps: __cutState.config.fps })
          : Math.max(0, Math.min(1, tf / activeTrans.dur));
        const pres = activeTrans.presentation || fade();
        if (typeof pres.component === "function") {
          const customRendered = __cutNormalizeNode(pres.component({
            children: sq.props.children,
            presentationProgress: prog,
            presentationDirection: phase
          }));
          for (let k = 0; k < customRendered.length; k++) out.push(customRendered[k]);
        } else {
          out.push({
            kind: "transition",
            tag: "transition",
            name: sq.props.name ? String(sq.props.name) : ("ts_" + idx),
            style: Object.assign({
              position: "absolute",
              top: 0,
              left: 0,
              right: 0,
              bottom: 0,
              width: "100%",
              height: "100%",
              display: "flex",
              flexDirection: "column"
            }, sq.props.style || {}),
            text: null,
            media: null,
            transition: {
              presentation: String(pres.type || "fade"),
              progress: Math.max(0, Math.min(1, Number(prog))),
              direction: pres.direction ? String(pres.direction) : null,
              phase
            },
            canvasOps: [],
            canvasWidth: null,
            canvasHeight: null,
            children: kids
          });
        }
      } else {
        out.push({
          kind: "box",
          tag: "sequence",
          name: sq.props.name ? String(sq.props.name) : ("ts_" + idx),
          style: Object.assign({
            position: "absolute",
            top: 0,
            left: 0,
            right: 0,
            bottom: 0,
            width: "100%",
            height: "100%",
            display: "flex",
            flexDirection: "column"
          }, sq.props.style || {}),
          text: null,
          media: null,
          canvasOps: [],
          canvasWidth: null,
          canvasHeight: null,
          children: kids
        });
      }
    }

    for (let oi = 0; oi < overlays.length; oi++) {
      const ov = overlays[oi];
      const localFrame = parentFrame - ov.start;
      if (localFrame < 0 || localFrame >= ov.dur) continue;
      const prevFrame = __cutState.frame;
      __cutState.frame = localFrame;
      let kids = [];
      try {
        kids = __cutNormalizeNode(ov.props.children);
      } finally {
        __cutState.frame = prevFrame;
      }
      for (let k = 0; k < kids.length; k++) out.push(kids[k]);
    }
    return out;
  }

  if (el.$$typeof === "cut.element") {
    if (el.type === __cutFragment) {
      return __cutNormalizeNode(el._children);
    }
    if (typeof el.type === "function") {
      const rendered = el.type(el.props || {});
      return __cutNormalizeNode(rendered);
    }
    if (typeof el.type === "string") {
      const tag = el.type;
      const p = el.props || {};
      const style = p.style ? Object.assign({}, p.style) : {};
      // Combine direct raw text leaves cleanly when an element only contains text literals.
      const kids = __cutNormalizeNode(el._children);
      if (kids.length > 0 && kids.every((k) => k.kind === "text" && k.tag === null)) {
        const joined = kids.map((k) => k.text || "").join("");
        return [{
          kind: "text",
          tag,
          name: p.name ? String(p.name) : null,
          style,
          text: joined,
          media: null,
          canvasOps: [],
          canvasWidth: null,
          canvasHeight: null,
          children: []
        }];
      }
      return [{
        kind: "box",
        tag,
        name: p.name ? String(p.name) : null,
        style,
        text: null,
        media: null,
        canvasOps: [],
        canvasWidth: null,
        canvasHeight: null,
        children: kids
      }];
    }
  }
  return [];
}

function __cutCaptureError(err, fallbackFile) {
  return {
    message: (err && err.message) ? String(err.message) : String(err),
    file: (err && err.__cutFile) ? String(err.__cutFile) : String(fallbackFile || ""),
    stack: (err && err.stack) ? String(err.stack) : "",
    line: (err && typeof err.lineNumber === "number") ? err.lineNumber : 0,
    column: (err && typeof err.columnNumber === "number") ? err.columnNumber : 0
  };
}

function __cutResetState(inputProps, timeoutMs, scale) {
  __cutState.frame = 0;
  __cutState.inputProps = inputProps || {};
  __cutState.compositions = [];
  __cutState.audioDirectives = [];
  __cutState.runtimeWarnings = [];
  __cutState.delayHandles = Object.create(null);
  __cutState.nextDelayHandle = 1;
  __cutState.defaultDelayTimeoutMs = typeof timeoutMs === "number" ? timeoutMs : 5000;
  __cutState.scale = typeof scale === "number" ? scale : 1.0;
  __cutState.cancelledReason = null;
  __cutState.currentFolder = null;
  __cutState.mathRandomCount = 0;
}

function __cutListCompositions(entryPath, inputProps) {
  try {
    __cutResetState(inputProps, 5000, 1.0);
    const mod = __cutLoadModule(entryPath);
    const rootComp = mod.RemotionRoot || mod.Root || mod.default;
    if (typeof rootComp === "function") {
      __cutNormalizeNode(rootComp(inputProps || {}));
    }
    const list = __cutState.compositions.map((c) => ({
      id: c.id,
      width: c.width,
      height: c.height,
      fps: c.fps,
      durationInFrames: c.durationInFrames,
      defaultProps: c.defaultProps,
      schema: c.schema,
      folder: c.folder,
      isStill: c.isStill
    }));
    return { ok: true, compositions: list };
  } catch (err) {
    return { ok: false, compositions: [], error: __cutCaptureError(err, entryPath) };
  }
}

function __cutEvaluateFrame(entryPath, compId, frame, inputProps, configOverride, timeoutMs, scale) {
  try {
    __cutResetState(inputProps, timeoutMs, scale);
    const mod = __cutLoadModule(entryPath);
    const rootCandidate = mod.RemotionRoot || mod.Root || mod.default;

    // First pass: check if entry exports a Root registering <Composition> / <Still> children.
    let targetComponent = null;
    let activeConfig = configOverride || { id: compId || "Main", width: 1920, height: 1080, fps: 30, durationInFrames: 150 };
    let resolvedProps = inputProps || {};

    let activeSchema = null;
    if (typeof rootCandidate === "function") {
      __cutState.frame = frame;
      __cutState.config = Object.assign({}, activeConfig);
      const probe = __cutNormalizeNode(rootCandidate(resolvedProps));
      if (__cutState.compositions.length > 0) {
        const chosen = compId
          ? __cutState.compositions.find((c) => c.id === compId)
          : __cutState.compositions[0];
        if (!chosen) {
          return {
            ok: false,
            error: { message: "COMPOSITION_NOT_FOUND:" + String(compId), file: entryPath, stack: "", line: 1, column: 1 }
          };
        }
        targetComponent = chosen.component;
        activeSchema = chosen.schema || null;
        activeConfig = configOverride || {
          id: chosen.id,
          width: chosen.width,
          height: chosen.height,
          fps: chosen.fps,
          durationInFrames: chosen.durationInFrames
        };
        resolvedProps = chosen.resolvedProps || Object.assign({}, chosen.defaultProps, inputProps || {});
      } else {
        // Direct component export (no <Composition> wrapper).
        const rootNode = probe.length === 1 ? probe[0] : {
          kind: "box",
          tag: "root",
          name: null,
          style: { width: activeConfig.width, height: activeConfig.height, display: "flex", flexDirection: "column" },
          text: null,
          media: null,
          canvasOps: [],
          canvasWidth: null,
          canvasHeight: null,
          children: probe
        };
        const pendingKeys = Object.keys(__cutState.delayHandles);
        return {
          ok: true,
          root: rootNode,
          config: activeConfig,
          audioDirectives: __cutState.audioDirectives,
          runtimeWarnings: __cutState.runtimeWarnings,
          pendingDelay: pendingKeys.length > 0 ? __cutState.delayHandles[pendingKeys[0]] : null,
          cancelledReason: __cutState.cancelledReason,
          schemaValidation: null
        };
      }
    } else if (compId && typeof mod[compId] === "function") {
      targetComponent = mod[compId];
    } else {
      throw new Error("Entry module must export a default component, Root, or RemotionRoot.");
    }

    // Second pass: evaluate selected composition component with its resolved config & props.
    __cutState.frame = frame;
    __cutState.config = Object.assign({}, activeConfig);
    __cutState.inputProps = resolvedProps;
    __cutState.audioDirectives = [];
    __cutState.delayHandles = Object.create(null);
    __cutState.cancelledReason = null;

    const nodes = __cutNormalizeNode(targetComponent(resolvedProps));
    const rootNode = nodes.length === 1 ? nodes[0] : {
      kind: "box",
      tag: "root",
      name: null,
      style: { width: activeConfig.width, height: activeConfig.height, display: "flex", flexDirection: "column" },
      text: null,
      media: null,
      canvasOps: [],
      canvasWidth: null,
      canvasHeight: null,
      children: nodes
    };
    const pendingKeys = Object.keys(__cutState.delayHandles);
    return {
      ok: true,
      root: rootNode,
      config: activeConfig,
      audioDirectives: __cutState.audioDirectives,
      runtimeWarnings: __cutState.runtimeWarnings,
      pendingDelay: pendingKeys.length > 0 ? __cutState.delayHandles[pendingKeys[0]] : null,
      cancelledReason: __cutState.cancelledReason,
      schemaValidation: activeSchema ? { schema: activeSchema, props: resolvedProps } : null
    };
  } catch (err) {
    return {
      ok: false,
      audioDirectives: __cutState.audioDirectives,
      runtimeWarnings: __cutState.runtimeWarnings,
      cancelledReason: __cutState.cancelledReason,
      error: __cutCaptureError(err, entryPath)
    };
  }
}
"###;
