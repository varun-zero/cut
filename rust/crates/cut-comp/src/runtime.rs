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

function __cutParseColor(str) {
  const s = String(str || "").trim().toLowerCase();
  if (s === "transparent") return [0, 0, 0, 0];
  if (s === "white") return [255, 255, 255, 1];
  if (s === "black") return [0, 0, 0, 1];
  if (s.startsWith("#")) {
    const h = s.slice(1);
    if (h.length === 3 || h.length === 4) {
      const r = parseInt(h[0] + h[0], 16);
      const g = parseInt(h[1] + h[1], 16);
      const b = parseInt(h[2] + h[2], 16);
      const a = h.length === 4 ? parseInt(h[3] + h[3], 16) / 255 : 1;
      return [r, g, b, a];
    }
    if (h.length === 6 || h.length === 8) {
      const r = parseInt(h.slice(0, 2), 16);
      const g = parseInt(h.slice(2, 4), 16);
      const b = parseInt(h.slice(4, 6), 16);
      const a = h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1;
      return [r, g, b, a];
    }
  }
  const rgbaM = s.match(/^rgba?\(\s*([0-9.]+)\s*[,\s]\s*([0-9.]+)\s*[,\s]\s*([0-9.]+)(?:\s*[,/]\s*([0-9.]+%?))?\s*\)$/);
  if (rgbaM) {
    let a = 1;
    if (rgbaM[4] !== undefined) {
      a = rgbaM[4].endsWith("%") ? parseFloat(rgbaM[4]) / 100 : parseFloat(rgbaM[4]);
    }
    return [parseFloat(rgbaM[1]), parseFloat(rgbaM[2]), parseFloat(rgbaM[3]), Math.max(0, Math.min(1, a))];
  }
  const hslM = s.match(/^hsla?\(\s*([-0-9.]+)(?:deg)?\s*[,\s]\s*([0-9.]+)%\s*[,\s]\s*([0-9.]+)%(?:\s*[,/]\s*([0-9.]+%?))?\s*\)$/);
  if (hslM) {
    const h = (((parseFloat(hslM[1]) % 360) + 360) % 360) / 360;
    const sat = Math.max(0, Math.min(1, parseFloat(hslM[2]) / 100));
    const lig = Math.max(0, Math.min(1, parseFloat(hslM[3]) / 100));
    let a = 1;
    if (hslM[4] !== undefined) {
      a = hslM[4].endsWith("%") ? parseFloat(hslM[4]) / 100 : parseFloat(hslM[4]);
    }
    const hue2rgb = (p, q, t) => {
      if (t < 0) t += 1;
      if (t > 1) t -= 1;
      if (t < 1 / 6) return p + (q - p) * 6 * t;
      if (t < 1 / 2) return q;
      if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
      return p;
    };
    let r, g, b;
    if (sat === 0) {
      r = g = b = lig;
    } else {
      const q = lig < 0.5 ? lig * (1 + sat) : lig + sat - lig * sat;
      const p = 2 * lig - q;
      r = hue2rgb(p, q, h + 1 / 3);
      g = hue2rgb(p, q, h);
      b = hue2rgb(p, q, h - 1 / 3);
    }
    return [Math.round(r * 255), Math.round(g * 255), Math.round(b * 255), Math.max(0, Math.min(1, a))];
  }
  return null;
}

function __cutRgbToHsl(r, g, b) {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  let h = 0, s = 0;
  const l = (max + min) / 2;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) * 60;
    else if (max === g) h = ((b - r) / d + 2) * 60;
    else h = ((r - g) / d + 4) * 60;
  }
  return [h, s, l];
}

function interpolateColors(input, inputRange, outputRange, options) {
  if (!Array.isArray(inputRange) || !Array.isArray(outputRange) || inputRange.length < 2 || inputRange.length !== outputRange.length) {
    return typeof __cutNativeInterpolateColors === "function"
      ? __cutNativeInterpolateColors(input, JSON.stringify(inputRange), JSON.stringify(outputRange))
      : String((outputRange && outputRange[0]) || "#000000");
  }
  const parsed = outputRange.map(__cutParseColor);
  if (parsed.some((c) => c === null)) {
    return typeof __cutNativeInterpolateColors === "function"
      ? __cutNativeInterpolateColors(input, JSON.stringify(inputRange), JSON.stringify(outputRange))
      : String(outputRange[0]);
  }
  let idx = 0;
  const last = inputRange.length - 1;
  if (input <= inputRange[0]) {
    const c = parsed[0];
    return c[3] >= 0.999 ? "rgb(" + Math.round(c[0]) + ", " + Math.round(c[1]) + ", " + Math.round(c[2]) + ")" : "rgba(" + Math.round(c[0]) + ", " + Math.round(c[1]) + ", " + Math.round(c[2]) + ", " + Number(c[3].toFixed(4)) + ")";
  }
  if (input >= inputRange[last]) {
    const c = parsed[last];
    return c[3] >= 0.999 ? "rgb(" + Math.round(c[0]) + ", " + Math.round(c[1]) + ", " + Math.round(c[2]) + ")" : "rgba(" + Math.round(c[0]) + ", " + Math.round(c[1]) + ", " + Math.round(c[2]) + ", " + Number(c[3].toFixed(4)) + ")";
  }
  for (let i = 0; i < last; i++) {
    if (input >= inputRange[i] && input <= inputRange[i + 1]) {
      idx = i;
      break;
    }
  }
  const span = inputRange[idx + 1] - inputRange[idx];
  const t = span === 0 ? 0 : Math.max(0, Math.min(1, (input - inputRange[idx]) / span));
  const c0 = parsed[idx];
  const c1 = parsed[idx + 1];
  const a = c0[3] + (c1[3] - c0[3]) * t;
  if (options && options.colorSpace === "hsl") {
    const hsl0 = __cutRgbToHsl(c0[0], c0[1], c0[2]);
    const hsl1 = __cutRgbToHsl(c1[0], c1[1], c1[2]);
    const dh = (((hsl1[0] - hsl0[0]) + 540) % 360) - 180;
    const h = ((hsl0[0] + dh * t) + 360) % 360;
    const s = hsl0[1] + (hsl1[1] - hsl0[1]) * t;
    const l = hsl0[2] + (hsl1[2] - hsl0[2]) * t;
    const rgb = __cutParseColor("hsl(" + h + ", " + (s * 100) + "%, " + (l * 100) + "%)");
    if (rgb) {
      return a >= 0.999
        ? "rgb(" + rgb[0] + ", " + rgb[1] + ", " + rgb[2] + ")"
        : "rgba(" + rgb[0] + ", " + rgb[1] + ", " + rgb[2] + ", " + Number(a.toFixed(4)) + ")";
    }
  }
  const r = Math.round(c0[0] + (c1[0] - c0[0]) * t);
  const g = Math.round(c0[1] + (c1[1] - c0[1]) * t);
  const b = Math.round(c0[2] + (c1[2] - c0[2]) * t);
  return a >= 0.999
    ? "rgb(" + r + ", " + g + ", " + b + ")"
    : "rgba(" + r + ", " + g + ", " + b + ", " + Number(a.toFixed(4)) + ")";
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
  const merged = __cutMergePropsStyle(p, {
    position: "absolute",
    top: 0,
    left: 0,
    right: 0,
    bottom: 0,
    width: "100%",
    height: "100%",
    display: "flex",
    flexDirection: "column"
  });
  const nextProps = Object.assign({}, p, { style: merged });
  delete nextProps.className;
  return __cutCreateElement("div", nextProps, p.children);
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

// 12. Missing Remotion Root / Runtime / Media Parity APIs
let __cutRegisteredRoot = null;
function registerRoot(component) {
  __cutRegisteredRoot = component;
  return component;
}
function getRemotionEnvironment() {
  return {
    isRendering: true,
    isStudio: false,
    isPlayer: false,
    isReadOnlyStudio: false,
    isCutNative: true
  };
}
function prefetch(src) {
  return {
    free: function() {},
    waitUntilDone: function() { return Promise.resolve(String(src || "")); }
  };
}
function useDelayRender() {
  return { delayRender, continueRender, cancelRender };
}
function getStaticFiles() {
  return [];
}
function IFrame(props) {
  const p = props || {};
  const merged = __cutMergePropsStyle(p, { position: "relative", overflow: "hidden" });
  const nextProps = Object.assign({}, p, { style: merged });
  delete nextProps.className;
  return __cutCreateElement("div", nextProps, p.children);
}
function none() {
  return { name: "none", props: {} };
}

// 13. CUT Cinema Superpowers (cut/fx — also exported directly on "cut" and "remotion")
function PostProcess(props) {
  return { $$typeof: "cut.post_process", props: props || {} };
}
function Particles(props) {
  return { $$typeof: "cut.particles", props: props || {} };
}
function CameraRig(props) {
  const p = props || {};
  const frame = __cutState.frame;
  const fps = Math.max(1, __cutState.config.fps || 30);
  const t = frame / fps;
  const shake = typeof p.shake === "number" ? Math.max(0, p.shake) : 0;
  const freq = typeof p.shakeFrequency === "number" ? p.shakeFrequency : 1.0;
  const seedStr = String(p.seed || "camera");
  let seedPhase = 0;
  for (let i = 0; i < seedStr.length; i++) seedPhase = (seedPhase * 31 + seedStr.charCodeAt(i)) % 628;
  const ph = seedPhase * 0.01;
  const shakeX = shake > 0 ? (Math.sin(t * 7.3 * freq + ph) * 0.65 + Math.sin(t * 17.9 * freq + ph * 1.7) * 0.35) * shake * 22 : 0;
  const shakeY = shake > 0 ? (Math.cos(t * 6.1 * freq + ph * 1.3) * 0.65 + Math.sin(t * 15.1 * freq + ph * 2.1) * 0.35) * shake * 18 : 0;
  const shakeRot = shake > 0 ? Math.sin(t * 9.7 * freq + ph * 0.9) * shake * 1.4 : 0;

  const tx = (typeof p.x === "number" ? p.x : 0) + shakeX;
  const ty = (typeof p.y === "number" ? p.y : 0) + shakeY;
  const zoom = typeof p.zoom === "number" ? p.zoom : 1;
  const rot = (typeof p.rotation === "number" ? p.rotation : 0) + shakeRot;
  const transform = "translate(" + tx.toFixed(2) + "px, " + ty.toFixed(2) + "px) scale(" + zoom.toFixed(4) + ") rotate(" + rot.toFixed(3) + "deg)";
  const merged = __cutMergePropsStyle(p, {
    position: "absolute",
    top: 0,
    left: 0,
    right: 0,
    bottom: 0,
    width: "100%",
    height: "100%",
    display: "flex",
    flexDirection: "column",
    transformOrigin: p.origin || "center center",
    transform
  });
  return __cutCreateElement("div", { style: merged }, p.children);
}
function KineticText(props) {
  const p = props || {};
  const rawText = p.text !== undefined ? String(p.text) : (typeof p.children === "string" ? p.children : "");
  const by = p.by === "char" ? "char" : "word";
  const preset = p.preset || "slideUp";
  const stagger = typeof p.stagger === "number" ? p.stagger : (by === "char" ? 1.5 : 3);
  const delay = typeof p.delay === "number" ? p.delay : 0;
  const springCfg = p.springConfig || { damping: 14, stiffness: 180, mass: 0.8 };
  const frame = __cutState.frame;
  const fps = __cutState.config.fps || 30;
  const units = by === "char" ? rawText.split("") : rawText.split(/\s+/).filter(Boolean);
  const baseStyle = __cutMergePropsStyle(p, {
    display: "flex",
    flexDirection: "row",
    flexWrap: "wrap",
    alignItems: "baseline",
    gap: p.gap !== undefined ? p.gap : (by === "char" ? 0 : "0.28em")
  });
  const textKeys = ["color", "fontSize", "fontWeight", "fontFamily", "fontStyle", "letterSpacing", "lineHeight", "textTransform", "textShadow"];
  const unitTextStyle = {};
  for (let i = 0; i < textKeys.length; i++) {
    if (baseStyle[textKeys[i]] !== undefined) unitTextStyle[textKeys[i]] = baseStyle[textKeys[i]];
  }
  if (p.gradient) {
    unitTextStyle.backgroundImage = String(p.gradient);
    unitTextStyle.backgroundClip = "text";
    unitTextStyle.color = "transparent";
  }
  const kids = units.map((unit, idx) => {
    const startF = delay + idx * stagger;
    const prog = preset === "typewriter"
      ? (frame >= startF ? 1 : 0)
      : spring({ frame: frame - startF, fps, config: springCfg });
    let opacity = Math.max(0, Math.min(1, prog));
    let transform = "";
    if (preset === "slideUp") {
      const y = (1 - prog) * 36;
      transform = "translateY(" + y.toFixed(2) + "px)";
    } else if (preset === "scale") {
      const sc = 0.6 + prog * 0.4;
      transform = "scale(" + sc.toFixed(4) + ")";
    } else if (preset === "wave") {
      const waveY = Math.sin((frame - startF) * 0.16) * 8 * prog + (1 - prog) * 28;
      transform = "translateY(" + waveY.toFixed(2) + "px)";
    }
    const st = Object.assign({}, unitTextStyle, {
      opacity,
      transform: transform || undefined
    });
    return __cutCreateElement("span", { key: idx, style: st }, unit === " " ? "\u00a0" : unit);
  });
  return __cutCreateElement("div", { style: baseStyle }, kids);
}
function GlowOrb(props) {
  const p = props || {};
  const color = p.color || "#38bdf8";
  const size = typeof p.size === "number" ? p.size : 520;
  const x = p.x !== undefined ? p.x : "50%";
  const y = p.y !== undefined ? p.y : "50%";
  const baseOpacity = typeof p.opacity === "number" ? p.opacity : 0.45;
  const pulseSpeed = typeof p.pulseSpeed === "number" ? p.pulseSpeed : 0;
  const t = __cutState.frame / Math.max(1, __cutState.config.fps || 30);
  const pulse = pulseSpeed > 0 ? (0.86 + 0.14 * Math.sin(t * pulseSpeed * Math.PI * 2)) : 1;
  const st = __cutMergePropsStyle(p, {
    position: "absolute",
    left: x,
    top: y,
    width: size,
    height: size,
    borderRadius: size / 2,
    transform: "translate(-50%, -50%) scale(" + pulse.toFixed(4) + ")",
    backgroundImage: "radial-gradient(circle, " + color + " 0%, rgba(0,0,0,0) 70%)",
    opacity: baseOpacity,
    mixBlendMode: p.blendMode || "screen"
  });
  return __cutCreateElement("div", { style: st }, null);
}
function GridBackdrop(props) {
  const p = props || {};
  const w = __cutState.config.width || 1920;
  const h = __cutState.config.height || 1080;
  const cell = Math.max(16, typeof p.cellSize === "number" ? p.cellSize : 64);
  const color = p.color || "rgba(255,255,255,0.08)";
  const lines = [];
  for (let x = 0; x <= w; x += cell) {
    lines.push(__cutCreateElement("line", { key: "vx" + x, x1: x, y1: 0, x2: x, y2: h, stroke: color, strokeWidth: 1 }, null));
  }
  for (let y = 0; y <= h; y += cell) {
    lines.push(__cutCreateElement("line", { key: "hy" + y, x1: 0, y1: y, x2: w, y2: y, stroke: color, strokeWidth: 1 }, null));
  }
  const st = __cutMergePropsStyle(p, {
    position: "absolute",
    top: 0,
    left: 0,
    width: "100%",
    height: "100%",
    opacity: typeof p.opacity === "number" ? p.opacity : 1
  });
  return __cutCreateElement("svg", { width: w, height: h, viewBox: "0 0 " + w + " " + h, style: st }, lines);
}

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
  Html5Video: Video,
  Audio,
  Html5Audio: Audio,
  IFrame,
  Gif,
  Lottie,
  Canvas,
  SvgPath,
  LightLeak,
  ThreeCanvas,
  Scene3D: ThreeCanvas,
  HtmlLayer,
  PostProcess,
  Particles,
  CameraRig,
  KineticText,
  GlowOrb,
  GridBackdrop,
  registerRoot,
  getRemotionEnvironment,
  prefetch,
  useDelayRender,
  getStaticFiles,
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
  cube,
  none
};

const __cutReactContexts = [];
function __cutCreateContext(defaultValue) {
  const ctx = {
    _currentValue: defaultValue,
    Provider: function ContextProvider(props) {
      const p = props || {};
      return { $$typeof: "cut.context_provider", ctx, value: p.value, children: p.children };
    },
    Consumer: function ContextConsumer(props) {
      const fn = props && props.children;
      return typeof fn === "function" ? fn(ctx._currentValue) : null;
    }
  };
  __cutReactContexts.push(ctx);
  return ctx;
}
function __cutUseContext(ctx) {
  return ctx ? ctx._currentValue : undefined;
}
let __cutIdCounter = 0;

const __cutReactExports = {
  createElement: __cutCreateElement,
  Fragment: __cutFragment,
  useMemo: (fn) => fn(),
  useCallback: (fn) => fn,
  useState: (init) => [typeof init === "function" ? init() : init, () => {}],
  useEffect: () => {},
  useLayoutEffect: () => {},
  useRef: (init) => ({ current: init }),
  useId: () => ":cut" + (++__cutIdCounter) + ":",
  createContext: __cutCreateContext,
  useContext: __cutUseContext,
  forwardRef: (renderFn) => function ForwardRefComponent(props) { return renderFn(props || {}, null); },
  memo: (Comp) => Comp,
  isValidElement: (x) => Boolean(x && typeof x === "object" && (x.$$typeof === "cut.element" || String(x.$$typeof || "").startsWith("cut."))),
  cloneElement: (el, extraProps, ...extraChildren) => {
    if (!el || typeof el !== "object") return el;
    const mergedProps = Object.assign({}, el.props || {}, extraProps || {});
    const kids = extraChildren.length > 0 ? extraChildren : (el._children !== undefined ? el._children : mergedProps.children);
    return __cutCreateElement(el.type, mergedProps, kids);
  },
  Children: {
    toArray: (c) => (c === null || c === undefined ? [] : (Array.isArray(c) ? c.flat(Infinity).filter((x) => x !== null && x !== undefined && typeof x !== "boolean") : [c])),
    map: (c, fn) => (c === null || c === undefined ? [] : (Array.isArray(c) ? c : [c]).map(fn)),
    forEach: (c, fn) => { (c === null || c === undefined ? [] : (Array.isArray(c) ? c : [c])).forEach(fn); },
    count: (c) => (c === null || c === undefined ? 0 : (Array.isArray(c) ? c.length : 1))
  }
};
__cutReactExports.default = __cutReactExports;

// 12. Ecosystem Shims (clsx, tailwind-merge, class-variance-authority, lucide-react)
function __cutClsx() {
  const out = [];
  function push(arg) {
    if (!arg) return;
    const t = typeof arg;
    if (t === "string" || t === "number") {
      out.push(String(arg));
    } else if (Array.isArray(arg)) {
      for (let i = 0; i < arg.length; i++) push(arg[i]);
    } else if (t === "object") {
      const keys = Object.keys(arg);
      for (let i = 0; i < keys.length; i++) {
        if (arg[keys[i]]) out.push(keys[i]);
      }
    }
  }
  for (let i = 0; i < arguments.length; i++) push(arguments[i]);
  return out.join(" ");
}

function __cutTwConflictGroup(cls) {
  if (/^(p|px|py|pt|pr|pb|pl)-/.test(cls)) return cls.split("-")[0];
  if (/^-?(m|mx|my|mt|mr|mb|ml)-/.test(cls)) return cls.replace(/^-/, "").split("-")[0];
  if (/^(w|h|min-w|max-w|min-h|max-h|size)-/.test(cls)) return cls.match(/^(min-w|max-w|min-h|max-h|w|h|size)-/)[1];
  if (/^(flex-row|flex-col|flex-row-reverse|flex-col-reverse)$/.test(cls)) return "flex-dir";
  if (/^(flex|inline-flex|grid|block|inline-block|hidden)$/.test(cls)) return "display";
  if (/^(relative|absolute|fixed|static)$/.test(cls)) return "position";
  if (/^(items|justify|self|gap|gap-x|gap-y|opacity|z|tracking|leading|origin|object)-/.test(cls)) return cls.match(/^(gap-x|gap-y|items|justify|self|gap|opacity|z|tracking|leading|origin|object)-/)[1];
  if (/^rounded($|-)/.test(cls)) return "rounded";
  if (/^shadow($|-)/.test(cls)) return "shadow";
  if (/^bg-(gradient|linear)-/.test(cls)) return "bg-grad";
  if (/^bg-/.test(cls)) return "bg";
  if (/^text-(left|center|right|justify)$/.test(cls)) return "text-align";
  if (/^text-(xs|sm|base|lg|xl|[2-9]xl|\[\d)/.test(cls)) return "text-size";
  if (/^text-/.test(cls)) return "text-color";
  if (/^font-(thin|extralight|light|normal|medium|semibold|bold|extrabold|black)$/.test(cls)) return "font-weight";
  if (/^font-(sans|serif|mono)$/.test(cls)) return "font-family";
  return cls;
}

function __cutTwMerge() {
  const joined = __cutClsx.apply(null, arguments);
  const tokens = joined.trim().split(/\s+/).filter(Boolean);
  const seen = Object.create(null);
  const order = [];
  for (let i = 0; i < tokens.length; i++) {
    const tok = tokens[i];
    const group = __cutTwConflictGroup(tok);
    if (seen[group] === undefined) {
      order.push(group);
    }
    seen[group] = tok;
  }
  return order.map((g) => seen[g]).join(" ");
}

function __cutCva(base, config) {
  const cfg = config || {};
  const variants = cfg.variants || {};
  const defaults = cfg.defaultVariants || {};
  return function(props) {
    const p = props || {};
    const parts = [base || ""];
    const vKeys = Object.keys(variants);
    for (let i = 0; i < vKeys.length; i++) {
      const k = vKeys[i];
      const val = p[k] !== undefined ? p[k] : defaults[k];
      if (val !== undefined && variants[k] && variants[k][val]) {
        parts.push(variants[k][val]);
      }
    }
    if (p.className) parts.push(p.className);
    if (p.class) parts.push(p.class);
    return __cutTwMerge.apply(null, parts);
  };
}

const __CUT_LUCIDE_PATHS = {
  Zap: [["polygon", { points: "13 2 3 14 12 14 11 22 21 10 12 10 13 2" }]],
  Sparkles: [["path", { d: "M12 3l1.9 5.8L20 11l-6.1 2.2L12 19l-1.9-5.8L4 11l6.1-2.2L12 3z" }], ["path", { d: "M5 3v4" }], ["path", { d: "M3 5h4" }], ["path", { d: "M19 17v4" }], ["path", { d: "M17 19h4" }]],
  Play: [["polygon", { points: "6 3 20 12 6 21 6 3" }]],
  Pause: [["rect", { x: 6, y: 4, width: 4, height: 16, rx: 1 }], ["rect", { x: 14, y: 4, width: 4, height: 16, rx: 1 }]],
  Check: [["path", { d: "M20 6 9 17l-5-5" }]],
  CheckCircle: [["circle", { cx: 12, cy: 12, r: 10 }], ["path", { d: "m9 12 2 2 4-4" }]],
  CheckCircle2: [["circle", { cx: 12, cy: 12, r: 10 }], ["path", { d: "m9 12 2 2 4-4" }]],
  CircleCheck: [["circle", { cx: 12, cy: 12, r: 10 }], ["path", { d: "m9 12 2 2 4-4" }]],
  ArrowRight: [["path", { d: "M5 12h14" }], ["path", { d: "m12 5 7 7-7 7" }]],
  ArrowUpRight: [["path", { d: "M7 7h10v10" }], ["path", { d: "M7 17 17 7" }]],
  ArrowLeft: [["path", { d: "m12 19-7-7 7-7" }], ["path", { d: "M19 12H5" }]],
  ArrowDown: [["path", { d: "M12 5v14" }], ["path", { d: "m19 12-7 7-7-7" }]],
  ChevronRight: [["path", { d: "m9 18 6-6-6-6" }]],
  ChevronLeft: [["path", { d: "m15 18-6-6 6-6" }]],
  Code: [["polyline", { points: "16 18 22 12 16 6" }], ["polyline", { points: "8 6 2 12 8 18" }]],
  Code2: [["path", { d: "m18 16 4-4-4-4" }], ["path", { d: "m6 8-4 4 4 4" }], ["path", { d: "m14.5 4-5 16" }]],
  Terminal: [["polyline", { points: "4 17 10 11 4 5" }], ["line", { x1: 12, x2: 20, y1: 19, y2: 19 }]],
  Cpu: [["rect", { x: 4, y: 4, width: 16, height: 16, rx: 2 }], ["rect", { x: 9, y: 9, width: 6, height: 6 }], ["path", { d: "M9 1v3M15 1v3M9 20v3M15 20v3M20 9h3M20 14h3M1 9h3M1 14h3" }]],
  Layers: [["polygon", { points: "12 2 2 7 12 12 22 7 12 2" }], ["polyline", { points: "2 17 12 22 22 17" }], ["polyline", { points: "2 12 12 17 22 12" }]],
  Film: [["rect", { x: 2, y: 2, width: 20, height: 20, rx: 2.18 }], ["line", { x1: 7, y1: 2, x2: 7, y2: 22 }], ["line", { x1: 17, y1: 2, x2: 17, y2: 22 }], ["line", { x1: 2, y1: 12, x2: 22, y2: 12 }]],
  Video: [["path", { d: "m22 8-6 4 6 4V8Z" }], ["rect", { x: 2, y: 6, width: 14, height: 12, rx: 2 }]],
  Music: [["path", { d: "M9 18V5l12-2v13" }], ["circle", { cx: 6, cy: 18, r: 3 }], ["circle", { cx: 18, cy: 16, r: 3 }]],
  Volume2: [["polygon", { points: "11 5 6 9 2 9 2 15 6 15 11 19 11 5" }], ["path", { d: "M15.54 8.46a5 5 0 0 1 0 7.07" }], ["path", { d: "M19.07 4.93a10 10 0 0 1 0 14.14" }]],
  Mic: [["path", { d: "M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z" }], ["path", { d: "M19 10v2a7 7 0 0 1-14 0v-2" }], ["line", { x1: 12, y1: 19, x2: 12, y2: 22 }]],
  Clock: [["circle", { cx: 12, cy: 12, r: 10 }], ["polyline", { points: "12 6 12 12 16 14" }]],
  Timer: [["line", { x1: 10, y1: 2, x2: 14, y2: 2 }], ["line", { x1: 12, y1: 14, x2: 15, y2: 11 }], ["circle", { cx: 12, cy: 14, r: 8 }]],
  Calendar: [["rect", { x: 3, y: 4, width: 18, height: 18, rx: 2 }], ["line", { x1: 16, y1: 2, x2: 16, y2: 6 }], ["line", { x1: 8, y1: 2, x2: 8, y2: 6 }], ["line", { x1: 3, y1: 10, x2: 21, y2: 10 }]],
  Globe: [["circle", { cx: 12, cy: 12, r: 10 }], ["line", { x1: 2, y1: 12, x2: 22, y2: 12 }], ["path", { d: "M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z" }]],
  Lock: [["rect", { x: 3, y: 11, width: 18, height: 11, rx: 2 }], ["path", { d: "M7 11V7a5 5 0 0 1 10 0v4" }]],
  Shield: [["path", { d: "M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" }]],
  Star: [["polygon", { points: "12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" }]],
  Heart: [["path", { d: "M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z" }]],
  Flame: [["path", { d: "M8.5 14.5A2.5 2.5 0 0 0 11 12c0-1.38-.5-2-1-3-1.072-2.143-.224-4.054 2-6 .5 2.5 2 4.9 4 6.5 2 1.6 3 3.5 3 5.5a7 7 0 1 1-14 0c0-1.153.433-2.294 1-3a2.5 2.5 0 0 0 2.5 2.5z" }]],
  Rocket: [["path", { d: "M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09z" }], ["path", { d: "m12 15-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2z" }]],
  TrendingUp: [["polyline", { points: "22 7 13.5 15.5 8.5 10.5 2 17" }], ["polyline", { points: "16 7 22 7 22 13" }]],
  BarChart2: [["line", { x1: 18, y1: 20, x2: 18, y2: 10 }], ["line", { x1: 12, y1: 20, x2: 12, y2: 4 }], ["line", { x1: 6, y1: 20, x2: 6, y2: 14 }]],
  BarChart3: [["path", { d: "M3 3v18h18" }], ["path", { d: "M18 17V9" }], ["path", { d: "M13 17V5" }], ["path", { d: "M8 17v-3" }]],
  Activity: [["polyline", { points: "22 12 18 12 15 21 9 3 6 12 2 12" }]],
  Database: [["ellipse", { cx: 12, cy: 5, rx: 9, ry: 3 }], ["path", { d: "M3 5v14a9 3 0 0 0 18 0V5" }], ["path", { d: "M3 12a9 3 0 0 0 18 0" }]],
  Server: [["rect", { x: 2, y: 2, width: 20, height: 8, rx: 2 }], ["rect", { x: 2, y: 14, width: 20, height: 8, rx: 2 }], ["line", { x1: 6, y1: 6, x2: 6.01, y2: 6 }], ["line", { x1: 6, y1: 18, x2: 6.01, y2: 18 }]],
  Cloud: [["path", { d: "M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z" }]],
  GitBranch: [["line", { x1: 6, y1: 3, x2: 6, y2: 15 }], ["circle", { cx: 18, cy: 6, r: 3 }], ["circle", { cx: 6, cy: 18, r: 3 }], ["path", { d: "M18 9a9 9 0 0 1-9 9" }]],
  GitCommit: [["circle", { cx: 12, cy: 12, r: 3 }], ["line", { x1: 3, y1: 12, x2: 9, y2: 12 }], ["line", { x1: 15, y1: 12, x2: 21, y2: 12 }]],
  Package: [["path", { d: "M16.5 9.4 7.55 4.24" }], ["path", { d: "M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z" }], ["polyline", { points: "3.29 7 12 12 20.71 7" }], ["line", { x1: 12, y1: 22, x2: 12, y2: 12 }]],
  Box: [["path", { d: "M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z" }], ["path", { d: "m3.3 7 8.7 5 8.7-5" }], ["path", { d: "M12 22V12" }]],
  Sliders: [["line", { x1: 4, y1: 21, x2: 4, y2: 14 }], ["line", { x1: 4, y1: 10, x2: 4, y2: 3 }], ["line", { x1: 12, y1: 21, x2: 12, y2: 12 }], ["line", { x1: 12, y1: 8, x2: 12, y2: 3 }], ["line", { x1: 20, y1: 21, x2: 20, y2: 16 }], ["line", { x1: 20, y1: 12, x2: 20, y2: 3 }]],
  Settings: [["circle", { cx: 12, cy: 12, r: 3 }], ["path", { d: "M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" }]],
  Search: [["circle", { cx: 11, cy: 11, r: 8 }], ["line", { x1: 21, y1: 21, x2: 16.65, y2: 16.65 }]],
  Filter: [["polygon", { points: "22 3 2 3 10 12.46 10 19 14 21 14 12.46 22 3" }]],
  Download: [["path", { d: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" }], ["polyline", { points: "7 10 12 15 17 10" }], ["line", { x1: 12, y1: 15, x2: 12, y2: 3 }]],
  Upload: [["path", { d: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" }], ["polyline", { points: "17 8 12 3 7 8" }], ["line", { x1: 12, y1: 3, x2: 12, y2: 15 }]],
  Share2: [["circle", { cx: 18, cy: 5, r: 3 }], ["circle", { cx: 6, cy: 12, r: 3 }], ["circle", { cx: 18, cy: 19, r: 3 }], ["line", { x1: 8.59, y1: 13.51, x2: 15.42, y2: 17.49 }], ["line", { x1: 15.41, y1: 6.51, x2: 8.59, y2: 10.49 }]],
  Eye: [["path", { d: "M2 12s3-7 10-7 10 7 10 7-3 7-10 7-10-7-10-7Z" }], ["circle", { cx: 12, cy: 12, r: 3 }]],
  AlertCircle: [["circle", { cx: 12, cy: 12, r: 10 }], ["line", { x1: 12, y1: 8, x2: 12, y2: 12 }], ["line", { x1: 12, y1: 16, x2: 12.01, y2: 16 }]],
  Info: [["circle", { cx: 12, cy: 12, r: 10 }], ["line", { x1: 12, y1: 16, x2: 12, y2: 12 }], ["line", { x1: 12, y1: 8, x2: 12.01, y2: 8 }]],
  X: [["line", { x1: 18, y1: 6, x2: 6, y2: 18 }], ["line", { x1: 6, y1: 6, x2: 18, y2: 18 }]],
  Plus: [["line", { x1: 12, y1: 5, x2: 12, y2: 19 }], ["line", { x1: 5, y1: 12, x2: 19, y2: 12 }]],
  Minus: [["line", { x1: 5, y1: 12, x2: 19, y2: 12 }]],
  RefreshCw: [["path", { d: "M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" }], ["path", { d: "M3 3v5h5" }], ["path", { d: "M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16" }], ["path", { d: "M16 16h5v5" }]],
  Award: [["circle", { cx: 12, cy: 8, r: 6 }], ["path", { d: "M15.477 12.89 17 22l-5-3-5 3 1.523-9.11" }]],
  Users: [["path", { d: "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" }], ["circle", { cx: 9, cy: 7, r: 4 }], ["path", { d: "M22 21v-2a4 4 0 0 0-3-3.87" }], ["path", { d: "M16 3.13a4 4 0 0 1 0 7.75" }]],
  MessageSquare: [["path", { d: "M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" }]],
  Send: [["line", { x1: 22, y1: 2, x2: 11, y2: 13 }], ["polygon", { points: "22 2 15 22 11 13 2 9 22 2" }]],
  FileCode: [["path", { d: "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z" }], ["polyline", { points: "14 2 14 8 20 8" }], ["path", { d: "m10 13-2 2 2 2" }], ["path", { d: "m14 17 2-2-2-2" }]],
  Folder: [["path", { d: "M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z" }]],
  Image: [["rect", { x: 3, y: 3, width: 18, height: 18, rx: 2 }], ["circle", { cx: 9, cy: 9, r: 2 }], ["path", { d: "m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21" }]],
  Wand2: [["path", { d: "m21.64 3.64-1.28-1.28a1.21 1.21 0 0 0-1.72 0L2.36 18.64a1.21 1.21 0 0 0 0 1.72l1.28 1.28a1.2 1.2 0 0 0 1.72 0L21.64 5.36a1.2 1.2 0 0 0 0-1.72Z" }], ["path", { d: "m14 7 3 3" }]],
  Gauge: [["path", { d: "m12 14 4-4" }], ["path", { d: "M3.34 19a10 10 0 1 1 17.32 0" }]],
  Command: [["path", { d: "M15 6v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3" }]],
  Braces: [["path", { d: "M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1" }], ["path", { d: "M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1" }]],
  Workflow: [["rect", { x: 3, y: 3, width: 8, height: 8, rx: 2 }], ["path", { d: "M7 11v4a2 2 0 0 0 2 2h4" }], ["rect", { x: 13, y: 13, width: 8, height: 8, rx: 2 }]]
};

function __cutMakeLucideIcon(name) {
  const shapes = __CUT_LUCIDE_PATHS[name] || [
    ["rect", { x: 3, y: 3, width: 18, height: 18, rx: 4 }],
    ["circle", { cx: 12, cy: 12, r: 4 }]
  ];
  return function LucideIcon(props) {
    const p = props || {};
    const size = p.size !== undefined ? p.size : 24;
    const strokeWidth = p.strokeWidth !== undefined ? p.strokeWidth : 2;
    const color = p.color || "currentColor";
    const children = shapes.map((s) => __cutCreateElement(s[0], s[1]));
    return __cutCreateElement("svg", {
      viewBox: "0 0 24 24",
      width: size,
      height: size,
      fill: p.fill || "none",
      stroke: color,
      strokeWidth,
      strokeLinecap: "round",
      strokeLinejoin: "round",
      color: p.color,
      className: p.className,
      style: p.style
    }, children);
  };
}

const __cutLucideTarget = {};
Object.keys(__CUT_LUCIDE_PATHS).forEach((k) => { __cutLucideTarget[k] = __cutMakeLucideIcon(k); });
const __cutLucideExports = typeof Proxy === "function"
  ? new Proxy(__cutLucideTarget, {
      get(target, prop) {
        if (typeof prop === "string" && prop in target) return target[prop];
        if (typeof prop === "string" && /^[A-Z]/.test(prop)) {
          target[prop] = __cutMakeLucideIcon(prop);
          return target[prop];
        }
        return target[prop];
      }
    })
  : __cutLucideTarget;

const __cutClsxExports = { clsx: __cutClsx, default: __cutClsx };
const __cutTwMergeExports = { twMerge: __cutTwMerge, twJoin: __cutClsx, default: __cutTwMerge };
const __cutCvaExports = { cva: __cutCva, cx: __cutClsx, default: __cutCva };

const __CUT_GOOGLE_FONT_NAMES = {
  JetBrainsMono: "JetBrains Mono",
  IBMPlexMono: "IBM Plex Mono",
  IBMPlexSans: "IBM Plex Sans",
  IBMPlexSerif: "IBM Plex Serif",
  DMSans: "DM Sans",
  DMMono: "DM Mono",
  DMSerifDisplay: "DM Serif Display",
  FiraCode: "Fira Code",
  FiraMono: "Fira Mono",
  FiraSans: "Fira Sans",
  SpaceGrotesk: "Space Grotesk",
  SpaceMono: "Space Mono",
  PlusJakartaSans: "Plus Jakarta Sans",
  PlayfairDisplay: "Playfair Display",
  SourceCodePro: "Source Code Pro",
  SourceSans3: "Source Sans 3",
  RobotoMono: "Roboto Mono",
  OpenSans: "Open Sans",
  GeistMono: "Geist Mono",
  InterTight: "Inter Tight"
};

function __cutResolveDynamicFontModule(spec) {
  const raw = spec.slice("@remotion/google-fonts/".length).trim();
  const family = __CUT_GOOGLE_FONT_NAMES[raw]
    || raw.replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/[_-]+/g, " ").trim()
    || "Inter";
  return {
    fontFamily: family,
    loadFont: () => ({
      fontFamily: family,
      waitUntilDone: () => Promise.resolve({ fontFamily: family })
    }),
    getInfo: () => ({ fontFamily: family, importName: raw })
  };
}

const __cutTransitionsExports = { TransitionSeries, linearTiming, springTiming, fade, slide, wipe, flip, clockWipe, iris, cube, none };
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
const __cutGifExports = { Gif, getGifDurationInSeconds: () => Promise.resolve(2.0), preloadGif: prefetch };
const __cutLottieExports = {
  Lottie,
  getLottieMetadata: (data) => ({
    durationInSeconds: data && data.fr ? ((data.op || 60) - (data.ip || 0)) / data.fr : 2.0,
    fps: (data && data.fr) || 30,
    width: (data && data.w) || 512,
    height: (data && data.h) || 512
  })
};
const __cutMediaExports = { Video, Audio, OffthreadVideo, Html5Video: Video, Html5Audio: Audio };
const __cutPreloadExports = {
  preloadVideo: prefetch,
  preloadAudio: prefetch,
  preloadImage: prefetch,
  preloadFont: prefetch,
  resolveRedirect: (url) => Promise.resolve(String(url || ""))
};
const __cutTailwindExports = { enableTailwind: (cfg) => cfg || {} };
function __cutZodStub(kind) {
  const schema = {
    _type: kind,
    parse: (v) => v,
    safeParse: (v) => ({ success: true, data: v }),
    optional: () => schema,
    default: (d) => Object.assign({}, schema, {
      _default: d,
      parse: (v) => (v === undefined ? d : v),
      safeParse: (v) => ({ success: true, data: v === undefined ? d : v })
    })
  };
  return schema;
}
const __cutZodTypesExports = {
  zColor: () => __cutZodStub("color"),
  zTextarea: () => __cutZodStub("textarea"),
  zMatrix: () => __cutZodStub("matrix")
};
const __cutFxExports = { PostProcess, Particles, CameraRig, KineticText, GlowOrb, GridBackdrop, LightLeak };

const __cutBuiltins = {
  "remotion": __cutRemotionExports,
  "cut": __cutRemotionExports,
  "react": __cutReactExports,
  "react/jsx-runtime": { jsx: __cutCreateElement, jsxs: __cutCreateElement, Fragment: __cutFragment },
  "lucide-react": __cutLucideExports,
  "clsx": __cutClsxExports,
  "tailwind-merge": __cutTwMergeExports,
  "class-variance-authority": __cutCvaExports,
  "@remotion/transitions": __cutTransitionsExports,
  "@remotion/transitions/fade": { fade },
  "@remotion/transitions/slide": { slide },
  "@remotion/transitions/wipe": { wipe },
  "@remotion/transitions/flip": { flip },
  "@remotion/transitions/clock-wipe": { clockWipe },
  "@remotion/transitions/iris": { iris },
  "@remotion/transitions/cube": { cube },
  "@remotion/transitions/none": { none },
  "@remotion/shapes": __cutShapesExports,
  "@remotion/paths": __cutPathsExports,
  "@remotion/noise": __cutNoiseExports,
  "@remotion/motion-blur": __cutMotionBlurExports,
  "@remotion/animation-utils": __cutAnimUtilsExports,
  "@remotion/layout-utils": __cutLayoutUtilsExports,
  "@remotion/media-utils": __cutMediaUtilsExports,
  "@remotion/media": __cutMediaExports,
  "@remotion/gif": __cutGifExports,
  "@remotion/lottie": __cutLottieExports,
  "@remotion/preload": __cutPreloadExports,
  "@remotion/tailwind": __cutTailwindExports,
  "@remotion/tailwind-v4": __cutTailwindExports,
  "@remotion/zod-types": __cutZodTypesExports,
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
  "cut/sfx": __cutSfxExports,
  "cut/fx": __cutFxExports,
  "cut/gif": __cutGifExports,
  "cut/lottie": __cutLottieExports
};

function __cutLoadModule(path) {
  if (__cutModuleCache[path]) return __cutModuleCache[path];
  const entry = __cutModules[path];
  if (!entry) {
    throw new Error("Module not found: " + path);
  }
  const modObj = { exports: {} };
  __cutModuleCache[path] = modObj.exports;
  const localRequire = function(spec) {
    if (__cutBuiltins[spec]) return __cutBuiltins[spec];
    if (typeof spec === "string" && spec.startsWith("@remotion/google-fonts/")) {
      return __cutResolveDynamicFontModule(spec);
    }
    const resolved = entry.depMap[spec];
    if (!resolved) {
      throw new Error("Cannot resolve module '" + spec + "' from '" + path + "'");
    }
    return __cutLoadModule(resolved);
  };
  const prevMod = __cutState.currentModule;
  __cutState.currentModule = path;
  try {
    const fn = new Function("exports", "module", "require", "__cutRequire", "__cutFilename", entry.code);
    fn(modObj.exports, modObj, localRequire, localRequire, path);
  } catch (err) {
    if (!err.__cutFile) err.__cutFile = path;
    throw err;
  } finally {
    __cutState.currentModule = prevMod;
  }
  __cutModuleCache[path] = modObj.exports;
  return modObj.exports;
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
      style: __cutMergePropsStyle(p, null),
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
      _lineCap: "butt",
      _lineJoin: "miter",
      _lineDashOffset: 0,
      _globalAlpha: 1,
      _font: "16px sans-serif",
      _textAlign: "left",
      set fillStyle(v) { this._fillStyle = String(v); ops.push({ op: "setFillStyle", color: String(v) }); },
      get fillStyle() { return this._fillStyle; },
      set strokeStyle(v) { this._strokeStyle = String(v); ops.push({ op: "setStrokeStyle", color: String(v) }); },
      get strokeStyle() { return this._strokeStyle; },
      set lineWidth(v) { this._lineWidth = Number(v); ops.push({ op: "setLineWidth", width: Number(v) }); },
      get lineWidth() { return this._lineWidth; },
      set lineCap(v) { this._lineCap = String(v); ops.push({ op: "setLineCap", cap: String(v) }); },
      get lineCap() { return this._lineCap; },
      set lineJoin(v) { this._lineJoin = String(v); ops.push({ op: "setLineJoin", join: String(v) }); },
      get lineJoin() { return this._lineJoin; },
      set lineDashOffset(v) { this._lineDashOffset = Number(v); ops.push({ op: "setLineDashOffset", offset: Number(v) }); },
      get lineDashOffset() { return this._lineDashOffset; },
      set globalAlpha(v) { this._globalAlpha = Number(v); ops.push({ op: "setGlobalAlpha", alpha: Number(v) }); },
      get globalAlpha() { return this._globalAlpha; },
      set font(v) { this._font = String(v); },
      get font() { return this._font; },
      set textAlign(v) { this._textAlign = String(v); },
      get textAlign() { return this._textAlign; },
      setLineDash(segs) {
        const arr = Array.isArray(segs) ? segs.map((n) => Number(n)).filter((n) => Number.isFinite(n) && n >= 0) : [];
        ops.push({ op: "setLineDash", segments: arr });
      },
      save() { ops.push({ op: "save" }); },
      restore() { ops.push({ op: "restore" }); },
      translate(x, y) { ops.push({ op: "translate", x: Number(x), y: Number(y) }); },
      scale(x, y) { ops.push({ op: "scale", x: Number(x), y: Number(y === undefined ? x : y) }); },
      rotate(angle) { ops.push({ op: "rotate", angle: Number(angle) }); },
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
      roundRect(x, y, width, height, radii) {
        const r = Array.isArray(radii) ? Number(radii[0] || 0) : Number(radii || 0);
        ops.push({ op: "roundRect", x: Number(x), y: Number(y), width: Number(width), height: Number(height), radius: Number.isFinite(r) ? r : 0 });
      },
      fillRect(x, y, width, height) { ops.push({ op: "fillRect", x: Number(x), y: Number(y), width: Number(width), height: Number(height) }); },
      strokeRect(x, y, width, height) { ops.push({ op: "strokeRect", x: Number(x), y: Number(y), width: Number(width), height: Number(height) }); },
      clearRect(x, y, width, height) { ops.push({ op: "clearRect", x: Number(x), y: Number(y), width: Number(width), height: Number(height) }); },
      fillText(text, x, y) {
        ops.push({ op: "fillText", text: String(text || ""), x: Number(x), y: Number(y), font: this._font, align: this._textAlign });
      },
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
      style: __cutMergePropsStyle(p, null),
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
      style: __cutMergePropsStyle(p, null),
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
      style: __cutMergePropsStyle(p, {
        position: "absolute",
        top: 0,
        left: 0,
        right: 0,
        bottom: 0,
        width: "100%",
        height: "100%"
      }),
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
      style: __cutMergePropsStyle(p, {
        width: typeof p.width === "number" ? p.width : "100%",
        height: typeof p.height === "number" ? p.height : "100%"
      }),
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
      style: __cutMergePropsStyle(p, { width: "100%", height: "100%" }),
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

  if (el.$$typeof === "cut.post_process") {
    const p = el.props || {};
    const kids = p.children !== undefined ? __cutNormalizeNode(p.children) : [];
    const baseStyle = kids.length > 0
      ? { position: "absolute", top: 0, left: 0, right: 0, bottom: 0, width: "100%", height: "100%", display: "flex", flexDirection: "column" }
      : { position: "absolute", top: 0, left: 0, right: 0, bottom: 0, width: "100%", height: "100%" };
    if (typeof p.opacity === "number") baseStyle.opacity = p.opacity;
    return [{
      kind: "post_process",
      tag: "post-process",
      name: p.name ? String(p.name) : "PostProcess",
      style: __cutMergePropsStyle(p, baseStyle),
      text: null,
      media: null,
      postProcess: {
        bloomStrength: typeof p.bloom === "number" ? p.bloom : (typeof p.bloomStrength === "number" ? p.bloomStrength : 0),
        bloomThreshold: typeof p.bloomThreshold === "number" ? p.bloomThreshold : 0.72,
        bloomRadius: typeof p.bloomRadius === "number" ? p.bloomRadius : 10,
        chromaticAberration: typeof p.chromaticAberration === "number" ? p.chromaticAberration : 0,
        vignette: typeof p.vignette === "number" ? p.vignette : 0,
        grain: typeof p.grain === "number" ? p.grain : 0,
        scanlines: typeof p.scanlines === "number" ? p.scanlines : 0,
        exposure: typeof p.exposure === "number" ? p.exposure : 0,
        contrast: typeof p.contrast === "number" ? p.contrast : 1,
        saturation: typeof p.saturation === "number" ? p.saturation : 1,
        temperature: typeof p.temperature === "number" ? p.temperature : 0,
        seed: typeof p.seed === "number" ? Math.max(0, Math.floor(p.seed)) : Math.max(0, Math.floor(__cutState.frame))
      },
      canvasOps: [],
      canvasWidth: null,
      canvasHeight: null,
      children: kids
    }];
  }

  if (el.$$typeof === "cut.particles") {
    const p = el.props || {};
    const baseStyle = { position: "absolute", top: 0, left: 0, right: 0, bottom: 0, width: "100%", height: "100%" };
    if (typeof p.opacity === "number") baseStyle.opacity = p.opacity;
    return [{
      kind: "particles",
      tag: "particles",
      name: p.name ? String(p.name) : "Particles",
      style: __cutMergePropsStyle(p, baseStyle),
      text: null,
      media: null,
      particles: {
        count: typeof p.count === "number" ? Math.max(0, Math.floor(p.count)) : 64,
        seed: p.seed !== undefined ? String(p.seed) : "cut-particles",
        mode: p.mode ? String(p.mode) : "ambient",
        colors: Array.isArray(p.colors) ? p.colors.map(String) : [],
        minSize: typeof p.minSize === "number" ? p.minSize : 2.0,
        maxSize: typeof p.maxSize === "number" ? p.maxSize : 8.0,
        speed: typeof p.speed === "number" ? p.speed : 1.0,
        glow: typeof p.glow === "number" ? p.glow : 0.7,
        frame: typeof p.frame === "number" ? p.frame : __cutState.frame,
        fps: typeof p.fps === "number" ? p.fps : (__cutState.config.fps || 30)
      },
      canvasOps: [],
      canvasWidth: null,
      canvasHeight: null,
      children: []
    }];
  }

  if (el.$$typeof === "cut.context_provider") {
    const prev = el.ctx._currentValue;
    el.ctx._currentValue = el.value;
    try {
      return __cutNormalizeNode(el.children);
    } finally {
      el.ctx._currentValue = prev;
    }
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
      const lowerTag = tag.toLowerCase();
      const p = el.props || {};

      if (lowerTag === "br") {
        return [{
          kind: "text",
          tag: null,
          name: null,
          style: {},
          text: "\n",
          richSpans: [],
          media: null,
          canvasOps: [],
          canvasWidth: null,
          canvasHeight: null,
          children: []
        }];
      }

      if (lowerTag === "svg") {
        return [__cutSerializeSvgRoot(el)];
      }

      const baseDefaults = {};
      if (lowerTag === "strong" || lowerTag === "b") {
        baseDefaults.fontWeight = 700;
      } else if (lowerTag === "em" || lowerTag === "i") {
        baseDefaults.fontStyle = "italic";
      } else if (lowerTag === "code") {
        baseDefaults.fontFamily = "JetBrains Mono, monospace";
      } else if (lowerTag === "pre") {
        baseDefaults.fontFamily = "JetBrains Mono, monospace";
        baseDefaults.whiteSpace = "pre";
      }
      const style = __cutMergePropsStyle(p, baseDefaults);
      const kids = __cutNormalizeNode(el._children);

      // Combine direct raw text leaves cleanly when an element only contains text literals.
      if (kids.length > 0 && kids.every((k) => k.kind === "text" && k.tag === null && (!k.richSpans || k.richSpans.length === 0))) {
        const joined = kids.map((k) => k.text || "").join("");
        return [{
          kind: "text",
          tag,
          name: p.name ? String(p.name) : null,
          style,
          text: joined,
          richSpans: [],
          media: null,
          canvasOps: [],
          canvasWidth: null,
          canvasHeight: null,
          children: []
        }];
      }

      // Merge pure inline styled spans (e.g. syntax-highlighted <span> tokens or <strong>/<em> prose)
      // into a single rich-text node so they flow on one baseline with exact per-span styling.
      const isNonFlexTextFlow = !style.display || style.display === "block" || style.display === "inline";
      if (isNonFlexTextFlow && kids.length > 0 && kids.every(__cutIsPureInlineTextNode)) {
        const spans = [];
        let joined = "";
        for (let i = 0; i < kids.length; i++) {
          const k = kids[i];
          if (k.richSpans && k.richSpans.length > 0) {
            for (let j = 0; j < k.richSpans.length; j++) {
              const rs = k.richSpans[j];
              joined += rs.text || "";
              spans.push({
                text: rs.text || "",
                style: __cutSanitizeStyle(Object.assign({}, k.style || {}, rs.style || {}))
              });
            }
          } else {
            const t = k.text || "";
            joined += t;
            spans.push({
              text: t,
              style: k.style || {}
            });
          }
        }
        return [{
          kind: "text",
          tag,
          name: p.name ? String(p.name) : null,
          style,
          text: joined,
          richSpans: spans,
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
        richSpans: [],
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

const __CUT_INLINE_TEXT_TAGS = {
  span: true, strong: true, b: true, em: true, i: true, code: true, small: true, mark: true, sub: true, sup: true, s: true, u: true, a: true
};

const __CUT_BOX_STYLE_KEYS = [
  "display", "position", "width", "height", "minWidth", "minHeight", "maxWidth", "maxHeight",
  "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInline", "paddingBlock",
  "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInline", "marginBlock",
  "background", "backgroundColor", "backgroundImage", "border", "borderWidth", "borderColor",
  "borderTop", "borderRight", "borderBottom", "borderLeft", "borderRadius", "boxShadow", "transform"
];

function __cutIsPureInlineTextNode(node) {
  if (!node || node.kind !== "text") return false;
  if (node.tag === null) return true;
  if (!__CUT_INLINE_TEXT_TAGS[String(node.tag).toLowerCase()]) return false;
  const st = node.style || {};
  for (let i = 0; i < __CUT_BOX_STYLE_KEYS.length; i++) {
    const v = st[__CUT_BOX_STYLE_KEYS[i]];
    if (v !== undefined && v !== null && v !== "") return false;
  }
  return true;
}

const __CUT_FLOAT_STYLE_KEYS = { opacity: true, flexGrow: true, flexShrink: true };
const __CUT_STRING_ONLY_KEYS = {
  display: true, position: true, flexDirection: true, flexWrap: true, justifyContent: true,
  alignItems: true, alignContent: true, alignSelf: true, justifySelf: true, placeItems: true,
  gridTemplateColumns: true, gridTemplateRows: true, transform: true, transformOrigin: true,
  clipPath: true, filter: true, backdropFilter: true, mixBlendMode: true, overflow: true,
  background: true, backgroundImage: true, backgroundColor: true, backgroundSize: true,
  backgroundPosition: true, backgroundClip: true, border: true, borderTop: true, borderRight: true, borderBottom: true,
  borderLeft: true, borderStyle: true, borderColor: true, borderTopColor: true,
  borderRightColor: true, borderBottomColor: true, borderLeftColor: true, boxShadow: true,
  color: true, fontStyle: true, fontFamily: true, fontVariantNumeric: true, textAlign: true,
  textTransform: true, textShadow: true, textDecoration: true, whiteSpace: true, objectFit: true
};

function __cutSanitizeStyle(raw) {
  if (!raw || typeof raw !== "object") return {};
  const out = {};
  const keys = Object.keys(raw);
  for (let i = 0; i < keys.length; i++) {
    const k = keys[i];
    const v = raw[k];
    if (v === undefined || v === null) continue;
    if (k === "WebkitBackgroundClip" || k === "webkitBackgroundClip") {
      out.backgroundClip = String(v);
      continue;
    }
    if (k === "WebkitTextFillColor" || k === "webkitTextFillColor") {
      if (String(v).trim().toLowerCase() === "transparent") out.color = "transparent";
      continue;
    }
    if (k === "zIndex") {
      const n = Number(v);
      if (Number.isFinite(n)) out.zIndex = Math.round(n);
      continue;
    }
    if (__CUT_FLOAT_STYLE_KEYS[k]) {
      const n = Number(v);
      if (Number.isFinite(n)) out[k] = n;
      continue;
    }
    if (__CUT_STRING_ONLY_KEYS[k]) {
      out[k] = String(v);
      continue;
    }
    if (typeof v === "number") {
      if (Number.isFinite(v)) out[k] = v;
    } else if (typeof v === "string") {
      out[k] = v;
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Native Tailwind CSS Utility Resolver (zero-browser GPU layout parity)
// ---------------------------------------------------------------------------
const __CUT_TW_PALETTE = {
  slate:   { 50:"#f8fafc",100:"#f1f5f9",200:"#e2e8f0",300:"#cbd5e1",400:"#94a3b8",500:"#64748b",600:"#475569",700:"#334155",800:"#1e293b",900:"#0f172a",950:"#020617" },
  gray:    { 50:"#f9fafb",100:"#f3f4f6",200:"#e5e7eb",300:"#d1d5db",400:"#9ca3af",500:"#6b7280",600:"#4b5563",700:"#374151",800:"#1f2937",900:"#111827",950:"#030712" },
  zinc:    { 50:"#fafafa",100:"#f4f4f5",200:"#e4e4e7",300:"#d4d4d8",400:"#a1a1aa",500:"#71717a",600:"#52525b",700:"#3f3f46",800:"#27272a",900:"#18181b",950:"#09090b" },
  neutral: { 50:"#fafafa",100:"#f5f5f5",200:"#e5e5e5",300:"#d4d4d4",400:"#a3a3a3",500:"#737373",600:"#525252",700:"#404040",800:"#262626",900:"#171717",950:"#0a0a0a" },
  stone:   { 50:"#fafaf9",100:"#f5f5f4",200:"#e7e5e4",300:"#d6d3d1",400:"#a8a29e",500:"#78716c",600:"#57534e",700:"#44403c",800:"#292524",900:"#1c1917",950:"#0c0a09" },
  red:     { 50:"#fef2f2",100:"#fee2e2",200:"#fecaca",300:"#fca5a5",400:"#f87171",500:"#ef4444",600:"#dc2626",700:"#b91c1c",800:"#991b1b",900:"#7f1d1d",950:"#450a0a" },
  orange:  { 50:"#fff7ed",100:"#ffedd5",200:"#fed7aa",300:"#fdba74",400:"#fb923c",500:"#f97316",600:"#ea580c",700:"#c2410c",800:"#9a3412",900:"#7c2d12",950:"#431407" },
  amber:   { 50:"#fffbeb",100:"#fef3c7",200:"#fde68a",300:"#fcd34d",400:"#fbbf24",500:"#f59e0b",600:"#d97706",700:"#b45309",800:"#92400e",900:"#78350f",950:"#451a03" },
  yellow:  { 50:"#fefce8",100:"#fef9c3",200:"#fef08a",300:"#fde047",400:"#facc15",500:"#eab308",600:"#ca8a04",700:"#a16207",800:"#854d0e",900:"#713f12",950:"#422006" },
  lime:    { 50:"#f7fee7",100:"#ecfccb",200:"#d9f99d",300:"#bef264",400:"#a3e635",500:"#84cc16",600:"#65a30d",700:"#4d7c0f",800:"#3f6212",900:"#365314",950:"#1a2e05" },
  green:   { 50:"#f0fdf4",100:"#dcfce7",200:"#bbf7d0",300:"#86efac",400:"#4ade80",500:"#22c55e",600:"#16a34a",700:"#15803d",800:"#166534",900:"#14532d",950:"#052e16" },
  emerald: { 50:"#ecfdf5",100:"#d1fae5",200:"#a7f3d0",300:"#6ee7b7",400:"#34d399",500:"#10b981",600:"#059669",700:"#047857",800:"#065f46",900:"#064e3b",950:"#022c22" },
  teal:    { 50:"#f0fdfa",100:"#ccfbf1",200:"#99f6e4",300:"#5eead4",400:"#2dd4bf",500:"#14b8a6",600:"#0d9488",700:"#0f766e",800:"#115e59",900:"#134e4a",950:"#042f2e" },
  cyan:    { 50:"#ecfeff",100:"#cffafe",200:"#a5f3fc",300:"#67e8f9",400:"#22d3ee",500:"#06b6d4",600:"#0891b2",700:"#0e7490",800:"#155e75",900:"#164e63",950:"#083344" },
  sky:     { 50:"#f0f9ff",100:"#e0f2fe",200:"#bae6fd",300:"#7dd3fc",400:"#38bdf8",500:"#0ea5e9",600:"#0284c7",700:"#0369a1",800:"#075985",900:"#0c4a6e",950:"#082f49" },
  blue:    { 50:"#eff6ff",100:"#dbeafe",200:"#bfdbfe",300:"#93c5fd",400:"#60a5fa",500:"#3b82f6",600:"#2563eb",700:"#1d4ed8",800:"#1e40af",900:"#1e3a8a",950:"#172554" },
  indigo:  { 50:"#eef2ff",100:"#e0e7ff",200:"#c7d2fe",300:"#a5b4fc",400:"#818cf8",500:"#6366f1",600:"#4f46e5",700:"#4338ca",800:"#3730a3",900:"#312e81",950:"#1e1b4b" },
  violet:  { 50:"#f5f3ff",100:"#ede9fe",200:"#ddd6fe",300:"#c4b5fd",400:"#a78bfa",500:"#8b5cf6",600:"#7c3aed",700:"#6d28d9",800:"#5b21b6",900:"#4c1d95",950:"#2e1065" },
  purple:  { 50:"#faf5ff",100:"#f3e8ff",200:"#e9d5ff",300:"#d8b4fe",400:"#c084fc",500:"#a855f7",600:"#9333ea",700:"#7e22ce",800:"#6b21a8",900:"#581c87",950:"#3b0764" },
  fuchsia: { 50:"#fdf4ff",100:"#fae8ff",200:"#f5d0fe",300:"#f0abfc",400:"#e879f9",500:"#d946ef",600:"#c026d3",700:"#a21caf",800:"#86198f",900:"#701a75",950:"#4a044e" },
  pink:    { 50:"#fdf2f8",100:"#fce7f3",200:"#fbcfe8",300:"#f9a8d4",400:"#f472b6",500:"#ec4899",600:"#db2777",700:"#be185d",800:"#9d174d",900:"#831843",950:"#500724" },
  rose:    { 50:"#fff1f2",100:"#ffe4e6",200:"#fecdd3",300:"#fda4af",400:"#fb7185",500:"#f43f5e",600:"#e11d48",700:"#be123c",800:"#9f1239",900:"#881337",950:"#4c0519" }
};

function __cutTwHexAlpha(hex, alpha) {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) return hex;
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  return "rgba(" + r + "," + g + "," + b + "," + Math.max(0, Math.min(1, alpha)) + ")";
}

function __cutTwColor(token) {
  if (!token) return null;
  let base = token;
  let alpha = null;
  const slashIdx = token.indexOf("/");
  if (slashIdx > 0) {
    base = token.slice(0, slashIdx);
    const aPart = token.slice(slashIdx + 1);
    if (aPart.startsWith("[") && aPart.endsWith("]")) {
      const parsed = parseFloat(aPart.slice(1, -1));
      if (Number.isFinite(parsed)) alpha = parsed > 1 ? parsed / 100 : parsed;
    } else {
      const parsed = parseFloat(aPart);
      if (Number.isFinite(parsed)) alpha = parsed / 100;
    }
  }
  let hex = null;
  if (base === "white") hex = "#ffffff";
  else if (base === "black") hex = "#000000";
  else if (base === "transparent") return "rgba(0,0,0,0)";
  else if (base === "current") return "currentColor";
  else if (base.startsWith("[") && base.endsWith("]")) {
    const inner = base.slice(1, -1).replace(/_/g, " ");
    if (inner.startsWith("#") && alpha !== null) return __cutTwHexAlpha(inner, alpha);
    return inner;
  } else {
    const dash = base.lastIndexOf("-");
    if (dash > 0) {
      const fam = base.slice(0, dash);
      const shade = base.slice(dash + 1);
      if (__CUT_TW_PALETTE[fam] && __CUT_TW_PALETTE[fam][shade]) {
        hex = __CUT_TW_PALETTE[fam][shade];
      }
    }
  }
  if (!hex) return null;
  return alpha !== null ? __cutTwHexAlpha(hex, alpha) : hex;
}

function __cutTwSpacing(token, neg) {
  if (token === undefined || token === null || token === "") return null;
  const sign = neg ? -1 : 1;
  if (token === "auto") return "auto";
  if (token === "full") return neg ? "-100%" : "100%";
  if (token === "screen") return "100%";
  if (token === "px") return sign * 1;
  if (token.startsWith("[") && token.endsWith("]")) {
    const inner = token.slice(1, -1).replace(/_/g, " ").trim();
    if (inner.endsWith("rem")) {
      const n = parseFloat(inner);
      if (Number.isFinite(n)) return sign * n * 16;
    }
    if (inner.endsWith("px")) {
      const n = parseFloat(inner);
      if (Number.isFinite(n)) return sign * n;
    }
    if (inner.endsWith("%")) return neg ? "-" + inner : inner;
    const n = parseFloat(inner);
    if (Number.isFinite(n) && String(n) === inner) return sign * n;
    return inner;
  }
  if (token.includes("/")) {
    const parts = token.split("/");
    const a = parseFloat(parts[0]);
    const b = parseFloat(parts[1]);
    if (Number.isFinite(a) && Number.isFinite(b) && b > 0) {
      return ((sign * a / b) * 100).toFixed(4).replace(/\.?0+$/, "") + "%";
    }
  }
  const n = parseFloat(token);
  if (Number.isFinite(n) && /^\d+(\.\d+)?$/.test(token)) {
    return sign * n * 4;
  }
  return null;
}

const __CUT_TW_TEXT_SIZES = {
  xs: [12, 1.333], sm: [14, 1.428], base: [16, 1.5], lg: [18, 1.555],
  xl: [20, 1.4], "2xl": [24, 1.333], "3xl": [30, 1.2], "4xl": [36, 1.111],
  "5xl": [48, 1.05], "6xl": [60, 1.02], "7xl": [72, 1.0], "8xl": [96, 1.0], "9xl": [128, 1.0]
};
const __CUT_TW_MAX_W = {
  xs: 320, sm: 384, md: 448, lg: 512, xl: 576, "2xl": 672,
  "3xl": 768, "4xl": 896, "5xl": 1024, "6xl": 1152, "7xl": 1280, full: "100%"
};
const __CUT_TW_RADII = {
  none: 0, sm: 2, "": 4, md: 6, lg: 8, xl: 12, "2xl": 16, "3xl": 24, full: "9999px"
};
const __CUT_TW_SHADOWS = {
  sm: "0 1px 2px rgba(0,0,0,0.25)",
  "": "0 1px 3px rgba(0,0,0,0.3), 0 1px 2px rgba(0,0,0,0.2)",
  md: "0 4px 6px rgba(0,0,0,0.3), 0 2px 4px rgba(0,0,0,0.2)",
  lg: "0 10px 15px rgba(0,0,0,0.35), 0 4px 6px rgba(0,0,0,0.2)",
  xl: "0 20px 25px rgba(0,0,0,0.4), 0 8px 10px rgba(0,0,0,0.25)",
  "2xl": "0 25px 50px rgba(0,0,0,0.55)",
  none: "none"
};
const __CUT_TW_BLUR = {
  none: 0, xs: 2, sm: 4, "": 8, md: 12, lg: 16, xl: 24, "2xl": 40, "3xl": 64
};
const __CUT_TW_GRAD_DIR = {
  r: "90deg", l: "270deg", t: "0deg", b: "180deg",
  tr: "45deg", tl: "315deg", br: "135deg", bl: "225deg"
};

function __cutTailwindToStyle(className) {
  if (!className || typeof className !== "string") return {};
  const tokens = className.trim().split(/\s+/);
  const st = {};
  let gradDir = null;
  let gradFrom = null;
  let gradVia = null;
  let gradTo = null;
  const transforms = [];
  const filters = [];
  let borderAllW = null;
  let borderAllColor = null;
  let borderStyle = "solid";
  const sideBorders = {};

  for (let i = 0; i < tokens.length; i++) {
    let raw = tokens[i];
    if (!raw) continue;
    // Handle variant prefixes: ignore interactive pseudo-states, apply desktop breakpoints.
    if (raw.includes(":")) {
      const parts = raw.split(":");
      const prefixes = parts.slice(0, -1);
      let skip = false;
      for (let pi = 0; pi < prefixes.length; pi++) {
        const pf = prefixes[pi];
        if (pf === "sm" || pf === "md" || pf === "lg" || pf === "xl" || pf === "2xl" || pf === "dark") {
          continue;
        }
        skip = true;
        break;
      }
      if (skip) continue;
      raw = parts[parts.length - 1];
    }
    const neg = raw.startsWith("-");
    const tok = neg ? raw.slice(1) : raw;

    // Display & position
    if (tok === "flex" || tok === "inline-flex") { st.display = "flex"; continue; }
    if (tok === "grid" || tok === "inline-grid") { st.display = "grid"; continue; }
    if (tok === "block" || tok === "inline-block") { st.display = "block"; continue; }
    if (tok === "hidden") { st.display = "none"; continue; }
    if (tok === "relative" || tok === "absolute" || tok === "fixed") { st.position = tok === "fixed" ? "absolute" : tok; continue; }

    // Flex / alignment
    if (tok === "flex-row") { st.flexDirection = "row"; continue; }
    if (tok === "flex-col") { st.flexDirection = "column"; continue; }
    if (tok === "flex-row-reverse") { st.flexDirection = "row-reverse"; continue; }
    if (tok === "flex-col-reverse") { st.flexDirection = "column-reverse"; continue; }
    if (tok === "flex-wrap") { st.flexWrap = "wrap"; continue; }
    if (tok === "flex-nowrap") { st.flexWrap = "nowrap"; continue; }
    if (tok === "flex-1") { st.flexGrow = 1; st.flexShrink = 1; st.flexBasis = 0; continue; }
    if (tok === "flex-auto") { st.flexGrow = 1; st.flexShrink = 1; st.flexBasis = "auto"; continue; }
    if (tok === "flex-none") { st.flexGrow = 0; st.flexShrink = 0; continue; }
    if (tok === "grow") { st.flexGrow = 1; continue; }
    if (tok === "grow-0") { st.flexGrow = 0; continue; }
    if (tok === "shrink") { st.flexShrink = 1; continue; }
    if (tok === "shrink-0") { st.flexShrink = 0; continue; }

    if (tok === "items-start") { st.alignItems = "flex-start"; continue; }
    if (tok === "items-center") { st.alignItems = "center"; continue; }
    if (tok === "items-end") { st.alignItems = "flex-end"; continue; }
    if (tok === "items-stretch") { st.alignItems = "stretch"; continue; }
    if (tok === "items-baseline") { st.alignItems = "baseline"; continue; }

    if (tok === "justify-start") { st.justifyContent = "flex-start"; continue; }
    if (tok === "justify-center") { st.justifyContent = "center"; continue; }
    if (tok === "justify-end") { st.justifyContent = "flex-end"; continue; }
    if (tok === "justify-between") { st.justifyContent = "space-between"; continue; }
    if (tok === "justify-around") { st.justifyContent = "space-around"; continue; }
    if (tok === "justify-evenly") { st.justifyContent = "space-evenly"; continue; }

    if (tok === "self-start") { st.alignSelf = "flex-start"; continue; }
    if (tok === "self-center") { st.alignSelf = "center"; continue; }
    if (tok === "self-end") { st.alignSelf = "flex-end"; continue; }
    if (tok === "self-stretch") { st.alignSelf = "stretch"; continue; }
    if (tok === "place-items-center") { st.placeItems = "center"; st.alignItems = "center"; st.justifyContent = "center"; continue; }

    // Grid
    if (tok.startsWith("grid-cols-")) {
      const rest = tok.slice(10);
      if (rest.startsWith("[") && rest.endsWith("]")) {
        st.gridTemplateColumns = rest.slice(1, -1).replace(/_/g, " ");
      } else {
        const n = parseInt(rest, 10);
        if (Number.isFinite(n) && n > 0) st.gridTemplateColumns = "repeat(" + n + ", 1fr)";
      }
      continue;
    }

    // Gap
    if (tok.startsWith("gap-x-")) { const v = __cutTwSpacing(tok.slice(6), false); if (v !== null) st.columnGap = v; continue; }
    if (tok.startsWith("gap-y-")) { const v = __cutTwSpacing(tok.slice(6), false); if (v !== null) st.rowGap = v; continue; }
    if (tok.startsWith("gap-")) { const v = __cutTwSpacing(tok.slice(4), false); if (v !== null) st.gap = v; continue; }

    // Inset / positioning
    if (tok.startsWith("inset-x-")) { const v = __cutTwSpacing(tok.slice(8), neg); if (v !== null) { st.left = v; st.right = v; } continue; }
    if (tok.startsWith("inset-y-")) { const v = __cutTwSpacing(tok.slice(8), neg); if (v !== null) { st.top = v; st.bottom = v; } continue; }
    if (tok.startsWith("inset-")) { const v = __cutTwSpacing(tok.slice(6), neg); if (v !== null) st.inset = v; continue; }
    if (tok.startsWith("top-")) { const v = __cutTwSpacing(tok.slice(4), neg); if (v !== null) st.top = v; continue; }
    if (tok.startsWith("right-")) { const v = __cutTwSpacing(tok.slice(6), neg); if (v !== null) st.right = v; continue; }
    if (tok.startsWith("bottom-")) { const v = __cutTwSpacing(tok.slice(7), neg); if (v !== null) st.bottom = v; continue; }
    if (tok.startsWith("left-")) { const v = __cutTwSpacing(tok.slice(5), neg); if (v !== null) st.left = v; continue; }

    // Padding & Margin
    if (tok.startsWith("px-")) { const v = __cutTwSpacing(tok.slice(3), false); if (v !== null) { st.paddingLeft = v; st.paddingRight = v; } continue; }
    if (tok.startsWith("py-")) { const v = __cutTwSpacing(tok.slice(3), false); if (v !== null) { st.paddingTop = v; st.paddingBottom = v; } continue; }
    if (tok.startsWith("pt-")) { const v = __cutTwSpacing(tok.slice(3), false); if (v !== null) st.paddingTop = v; continue; }
    if (tok.startsWith("pr-")) { const v = __cutTwSpacing(tok.slice(3), false); if (v !== null) st.paddingRight = v; continue; }
    if (tok.startsWith("pb-")) { const v = __cutTwSpacing(tok.slice(3), false); if (v !== null) st.paddingBottom = v; continue; }
    if (tok.startsWith("pl-")) { const v = __cutTwSpacing(tok.slice(3), false); if (v !== null) st.paddingLeft = v; continue; }
    if (tok.startsWith("p-")) { const v = __cutTwSpacing(tok.slice(2), false); if (v !== null) st.padding = v; continue; }

    if (tok.startsWith("mx-")) { const v = __cutTwSpacing(tok.slice(3), neg); if (v !== null) { st.marginLeft = v; st.marginRight = v; } continue; }
    if (tok.startsWith("my-")) { const v = __cutTwSpacing(tok.slice(3), neg); if (v !== null) { st.marginTop = v; st.marginBottom = v; } continue; }
    if (tok.startsWith("mt-")) { const v = __cutTwSpacing(tok.slice(3), neg); if (v !== null) st.marginTop = v; continue; }
    if (tok.startsWith("mr-")) { const v = __cutTwSpacing(tok.slice(3), neg); if (v !== null) st.marginRight = v; continue; }
    if (tok.startsWith("mb-")) { const v = __cutTwSpacing(tok.slice(3), neg); if (v !== null) st.marginBottom = v; continue; }
    if (tok.startsWith("ml-")) { const v = __cutTwSpacing(tok.slice(3), neg); if (v !== null) st.marginLeft = v; continue; }
    if (tok.startsWith("m-")) { const v = __cutTwSpacing(tok.slice(2), neg); if (v !== null) st.margin = v; continue; }

    // Sizing
    if (tok.startsWith("min-w-")) { const v = __cutTwSpacing(tok.slice(6), false); if (v !== null) st.minWidth = v; continue; }
    if (tok.startsWith("max-w-")) {
      const rest = tok.slice(6);
      if (__CUT_TW_MAX_W[rest] !== undefined) st.maxWidth = __CUT_TW_MAX_W[rest];
      else { const v = __cutTwSpacing(rest, false); if (v !== null) st.maxWidth = v; }
      continue;
    }
    if (tok.startsWith("min-h-")) { const v = __cutTwSpacing(tok.slice(6), false); if (v !== null) st.minHeight = v; continue; }
    if (tok.startsWith("max-h-")) { const v = __cutTwSpacing(tok.slice(6), false); if (v !== null) st.maxHeight = v; continue; }
    if (tok.startsWith("size-")) { const v = __cutTwSpacing(tok.slice(5), false); if (v !== null) { st.width = v; st.height = v; } continue; }
    if (tok.startsWith("w-")) { const v = __cutTwSpacing(tok.slice(2), false); if (v !== null) st.width = v; continue; }
    if (tok.startsWith("h-")) { const v = __cutTwSpacing(tok.slice(2), false); if (v !== null) st.height = v; continue; }

    // Gradients & Backgrounds
    if (tok === "bg-clip-text" || tok === "bg-clip-border" || tok === "bg-clip-padding" || tok === "bg-clip-content") {
      st.backgroundClip = tok.slice(8);
      continue;
    }
    if (tok.startsWith("bg-gradient-to-") || tok.startsWith("bg-linear-to-")) {
      const dirKey = tok.startsWith("bg-gradient-to-") ? tok.slice(15) : tok.slice(13);
      if (__CUT_TW_GRAD_DIR[dirKey]) gradDir = __CUT_TW_GRAD_DIR[dirKey];
      continue;
    }
    if (tok.startsWith("from-")) { const c = __cutTwColor(tok.slice(5)); if (c) gradFrom = c; continue; }
    if (tok.startsWith("via-")) { const c = __cutTwColor(tok.slice(4)); if (c) gradVia = c; continue; }
    if (tok.startsWith("to-")) { const c = __cutTwColor(tok.slice(3)); if (c) gradTo = c; continue; }
    if (tok.startsWith("bg-")) {
      const rest = tok.slice(3);
      if (rest.startsWith("[") && rest.endsWith("]") && /gradient\(/i.test(rest)) {
        st.backgroundImage = rest.slice(1, -1).replace(/_/g, " ");
      } else {
        const c = __cutTwColor(rest);
        if (c) st.backgroundColor = c;
      }
      continue;
    }

    // Typography
    if (tok === "text-left" || tok === "text-center" || tok === "text-right" || tok === "text-justify") {
      st.textAlign = tok.slice(5); continue;
    }
    if (tok.startsWith("text-")) {
      const rest = tok.slice(5);
      if (__CUT_TW_TEXT_SIZES[rest]) {
        st.fontSize = __CUT_TW_TEXT_SIZES[rest][0];
        if (st.lineHeight === undefined) st.lineHeight = __CUT_TW_TEXT_SIZES[rest][1];
      } else if (rest.startsWith("[") && rest.endsWith("]") && /^\[\d/.test(rest)) {
        const v = __cutTwSpacing(rest, false);
        if (typeof v === "number") st.fontSize = v;
      } else {
        const c = __cutTwColor(rest);
        if (c) st.color = c;
      }
      continue;
    }
    if (tok === "font-thin") { st.fontWeight = 100; continue; }
    if (tok === "font-extralight") { st.fontWeight = 200; continue; }
    if (tok === "font-light") { st.fontWeight = 300; continue; }
    if (tok === "font-normal") { st.fontWeight = 400; continue; }
    if (tok === "font-medium") { st.fontWeight = 500; continue; }
    if (tok === "font-semibold") { st.fontWeight = 600; continue; }
    if (tok === "font-bold") { st.fontWeight = 700; continue; }
    if (tok === "font-extrabold") { st.fontWeight = 800; continue; }
    if (tok === "font-black") { st.fontWeight = 900; continue; }
    if (tok === "font-sans") { st.fontFamily = "Inter, DejaVu Sans, sans-serif"; continue; }
    if (tok === "font-serif") { st.fontFamily = "Georgia, serif"; continue; }
    if (tok === "font-mono") { st.fontFamily = "JetBrains Mono, DejaVu Sans Mono, monospace"; continue; }
    if (tok === "italic") { st.fontStyle = "italic"; continue; }
    if (tok === "not-italic") { st.fontStyle = "normal"; continue; }
    if (tok === "uppercase" || tok === "lowercase" || tok === "capitalize") { st.textTransform = tok; continue; }
    if (tok === "normal-case") { st.textTransform = "none"; continue; }
    if (tok === "tabular-nums") { st.fontVariantNumeric = "tabular-nums"; continue; }
    if (tok.startsWith("whitespace-")) { st.whiteSpace = tok.slice(11); continue; }
    if (tok.startsWith("tracking-")) {
      const r = tok.slice(9);
      const map = { tighter: "-0.05em", tight: "-0.025em", normal: "0em", wide: "0.025em", wider: "0.05em", widest: "0.1em" };
      if (map[r] !== undefined) st.letterSpacing = map[r];
      else if (r.startsWith("[") && r.endsWith("]")) st.letterSpacing = r.slice(1, -1);
      continue;
    }
    if (tok.startsWith("leading-")) {
      const r = tok.slice(8);
      const map = { none: 1.0, tight: 1.25, snug: 1.375, normal: 1.5, relaxed: 1.625, loose: 2.0 };
      if (map[r] !== undefined) st.lineHeight = map[r];
      else if (r.startsWith("[") && r.endsWith("]")) {
        const inner = r.slice(1, -1);
        const n = parseFloat(inner);
        if (Number.isFinite(n)) st.lineHeight = inner.endsWith("px") ? inner : n;
      } else {
        const n = parseFloat(r);
        if (Number.isFinite(n)) st.lineHeight = (n * 4) + "px";
      }
      continue;
    }

    // Borders & Radius
    if (tok === "border-solid" || tok === "border-dashed" || tok === "border-dotted") {
      borderStyle = tok.slice(7);
      st.borderStyle = borderStyle;
      continue;
    }
    if (tok === "border") { borderAllW = 1; continue; }
    if (/^border-(0|2|4|8)$/.test(tok)) { borderAllW = parseInt(tok.slice(7), 10); continue; }
    if (/^border-([trbl])(?:-(0|2|4|8))?$/.test(tok)) {
      const m = tok.match(/^border-([trbl])(?:-(0|2|4|8))?$/);
      const side = m[1];
      const w = m[2] !== undefined ? parseInt(m[2], 10) : 1;
      if (!sideBorders[side]) sideBorders[side] = {};
      sideBorders[side].w = w;
      continue;
    }
    if (tok.startsWith("border-")) {
      const rest = tok.slice(7);
      if (/^[trbl]-/.test(rest)) {
        const side = rest[0];
        const c = __cutTwColor(rest.slice(2));
        if (c) {
          if (!sideBorders[side]) sideBorders[side] = {};
          sideBorders[side].c = c;
        }
      } else {
        const c = __cutTwColor(rest);
        if (c) borderAllColor = c;
      }
      continue;
    }
    if (tok === "rounded") { st.borderRadius = 4; continue; }
    if (tok.startsWith("rounded-")) {
      const rest = tok.slice(8);
      if (__CUT_TW_RADII[rest] !== undefined) {
        st.borderRadius = __CUT_TW_RADII[rest];
      } else if (rest.startsWith("[") && rest.endsWith("]")) {
        const v = __cutTwSpacing(rest, false);
        if (v !== null) st.borderRadius = v;
      }
      continue;
    }

    // Shadows, Blur, Opacity, Z-index, Overflow, Object-fit
    if (tok === "shadow") { st.boxShadow = __CUT_TW_SHADOWS[""]; continue; }
    if (tok.startsWith("shadow-")) {
      const rest = tok.slice(7);
      if (__CUT_TW_SHADOWS[rest] !== undefined) st.boxShadow = __CUT_TW_SHADOWS[rest];
      else if (rest.startsWith("[") && rest.endsWith("]")) st.boxShadow = rest.slice(1, -1).replace(/_/g, " ");
      continue;
    }
    if (tok === "drop-shadow") { filters.push("drop-shadow(0 2px 4px rgba(0,0,0,0.35))"); continue; }
    if (tok.startsWith("drop-shadow-")) {
      const r = tok.slice(12);
      if (r === "sm") filters.push("drop-shadow(0 1px 2px rgba(0,0,0,0.25))");
      else if (r === "md") filters.push("drop-shadow(0 4px 6px rgba(0,0,0,0.35))");
      else if (r === "lg") filters.push("drop-shadow(0 10px 14px rgba(0,0,0,0.4))");
      else if (r === "xl") filters.push("drop-shadow(0 16px 20px rgba(0,0,0,0.45))");
      else if (r === "2xl") filters.push("drop-shadow(0 24px 28px rgba(0,0,0,0.55))");
      else if (r.startsWith("[") && r.endsWith("]")) filters.push("drop-shadow(" + r.slice(1, -1).replace(/_/g, " ") + ")");
      continue;
    }
    if (tok === "ring" || /^ring-(1|2|4|8)$/.test(tok)) {
      const rw = tok === "ring" ? 3 : parseInt(tok.slice(5), 10);
      st.boxShadow = "0 0 0 " + rw + "px rgba(59,130,246,0.5)";
      continue;
    }
    if (tok.startsWith("ring-")) {
      const rc = __cutTwColor(tok.slice(5));
      if (rc) st.boxShadow = "0 0 0 2px " + rc;
      continue;
    }
    if (tok === "backdrop-blur") { st.backdropFilter = "blur(8px)"; continue; }
    if (tok.startsWith("backdrop-blur-")) {
      const r = tok.slice(14);
      if (__CUT_TW_BLUR[r] !== undefined) st.backdropFilter = "blur(" + __CUT_TW_BLUR[r] + "px)";
      else if (r.startsWith("[") && r.endsWith("]")) st.backdropFilter = "blur(" + r.slice(1, -1) + ")";
      continue;
    }
    if (tok === "blur") { filters.push("blur(8px)"); continue; }
    if (tok.startsWith("blur-")) {
      const r = tok.slice(5);
      if (__CUT_TW_BLUR[r] !== undefined) filters.push("blur(" + __CUT_TW_BLUR[r] + "px)");
      else if (r.startsWith("[") && r.endsWith("]")) filters.push("blur(" + r.slice(1, -1) + ")");
      continue;
    }
    if (tok.startsWith("opacity-")) {
      const n = parseFloat(tok.slice(8));
      if (Number.isFinite(n)) st.opacity = Math.max(0, Math.min(1, n / 100));
      continue;
    }
    if (tok.startsWith("z-")) {
      const r = tok.slice(2);
      const n = r.startsWith("[") && r.endsWith("]") ? parseInt(r.slice(1, -1), 10) : parseInt(r, 10);
      if (Number.isFinite(n)) st.zIndex = neg ? -n : n;
      continue;
    }
    if (tok === "overflow-hidden" || tok === "overflow-clip" || tok === "overflow-visible") {
      st.overflow = tok.slice(9); continue;
    }
    if (tok === "object-cover" || tok === "object-contain" || tok === "object-fill") {
      st.objectFit = tok.slice(7); continue;
    }
    if (tok.startsWith("mix-blend-")) { st.mixBlendMode = tok.slice(10); continue; }

    // Transforms (2D + 3D perspective/tilt)
    if (tok.startsWith("perspective-")) {
      const r = tok.slice(12);
      const n = r.startsWith("[") && r.endsWith("]") ? parseFloat(r.slice(1, -1)) : parseFloat(r);
      if (Number.isFinite(n)) transforms.push("perspective(" + n + "px)");
      continue;
    }
    if (tok.startsWith("rotate-x-")) {
      const n = parseFloat(tok.slice(9));
      if (Number.isFinite(n)) transforms.push("rotateX(" + (neg ? -n : n) + "deg)");
      continue;
    }
    if (tok.startsWith("rotate-y-")) {
      const n = parseFloat(tok.slice(9));
      if (Number.isFinite(n)) transforms.push("rotateY(" + (neg ? -n : n) + "deg)");
      continue;
    }
    if (tok.startsWith("scale-")) {
      const n = parseFloat(tok.slice(6));
      if (Number.isFinite(n)) transforms.push("scale(" + (n / 100) + ")");
      continue;
    }
    if (tok.startsWith("rotate-")) {
      const n = parseFloat(tok.slice(7));
      if (Number.isFinite(n)) transforms.push("rotate(" + (neg ? -n : n) + "deg)");
      continue;
    }
    if (tok.startsWith("translate-x-")) {
      const v = __cutTwSpacing(tok.slice(12), neg);
      if (v !== null) transforms.push("translateX(" + (typeof v === "number" ? v + "px" : v) + ")");
      continue;
    }
    if (tok.startsWith("translate-y-")) {
      const v = __cutTwSpacing(tok.slice(12), neg);
      if (v !== null) transforms.push("translateY(" + (typeof v === "number" ? v + "px" : v) + ")");
      continue;
    }
    if (tok.startsWith("origin-")) {
      st.transformOrigin = tok.slice(7).replace(/-/g, " ");
      continue;
    }
  }

  if (gradDir && (gradFrom || gradTo)) {
    const stops = [gradFrom || "rgba(0,0,0,0)"];
    if (gradVia) stops.push(gradVia);
    stops.push(gradTo || "rgba(0,0,0,0)");
    st.backgroundImage = "linear-gradient(" + gradDir + ", " + stops.join(", ") + ")";
  }
  if (borderAllW !== null) {
    st.borderWidth = borderAllW;
    if (borderAllColor) st.borderColor = borderAllColor;
    else if (!st.borderColor) st.borderColor = "rgba(255,255,255,0.15)";
  } else if (borderAllColor) {
    st.borderColor = borderAllColor;
  }
  const sideMap = { t: "borderTop", r: "borderRight", b: "borderBottom", l: "borderLeft" };
  const sKeys = Object.keys(sideBorders);
  for (let i = 0; i < sKeys.length; i++) {
    const sk = sKeys[i];
    const info = sideBorders[sk];
    const bw = info.w !== undefined ? info.w : (borderAllW !== null ? borderAllW : 1);
    const bc = info.c || borderAllColor || "rgba(255,255,255,0.15)";
    st[sideMap[sk]] = bw + "px " + borderStyle + " " + bc;
  }
  if (transforms.length > 0) st.transform = transforms.join(" ");
  if (filters.length > 0) st.filter = filters.join(" ");
  return st;
}

function __cutMergePropsStyle(p, baseDefaults) {
  const tw = p && p.className ? __cutTailwindToStyle(p.className) : null;
  const raw = Object.assign({}, baseDefaults || {}, tw || {}, (p && p.style) || {});
  return __cutSanitizeStyle(raw);
}

const __CUT_SVG_CAMEL_ATTRS = {
  viewBox: "viewBox",
  preserveAspectRatio: "preserveAspectRatio",
  gradientUnits: "gradientUnits",
  gradientTransform: "gradientTransform",
  patternUnits: "patternUnits",
  patternTransform: "patternTransform",
  patternContentUnits: "patternContentUnits",
  clipPathUnits: "clipPathUnits",
  maskUnits: "maskUnits",
  maskContentUnits: "maskContentUnits",
  filterUnits: "filterUnits",
  primitiveUnits: "primitiveUnits",
  stdDeviation: "stdDeviation",
  baseFrequency: "baseFrequency",
  numOctaves: "numOctaves",
  spreadMethod: "spreadMethod",
  markerWidth: "markerWidth",
  markerHeight: "markerHeight",
  markerUnits: "markerUnits",
  refX: "refX",
  refY: "refY",
  textLength: "textLength",
  lengthAdjust: "lengthAdjust",
  startOffset: "startOffset",
  pathLength: "pathLength",
  tableValues: "tableValues",
  kernelMatrix: "kernelMatrix",
  surfaceScale: "surfaceScale",
  specularConstant: "specularConstant",
  specularExponent: "specularExponent",
  diffuseConstant: "diffuseConstant",
  limitingConeAngle: "limitingConeAngle",
  pointsAtX: "pointsAtX",
  pointsAtY: "pointsAtY",
  pointsAtZ: "pointsAtZ",
  xChannelSelector: "xChannelSelector",
  yChannelSelector: "yChannelSelector",
  edgeMode: "edgeMode",
  stitchTiles: "stitchTiles",
  xlinkHref: "href",
  className: "class"
};

function __cutEscapeXmlAttr(val) {
  return String(val)
    .replace(/&/g, "&amp;")
    .replace(/"/g, "&quot;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
}

function __cutEscapeXmlText(val) {
  return String(val)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
}

function __cutToKebab(name) {
  if (__CUT_SVG_CAMEL_ATTRS[name]) return __CUT_SVG_CAMEL_ATTRS[name];
  return name.replace(/([A-Z])/g, "-$1").toLowerCase();
}

function __cutStyleObjToCss(st) {
  if (!st || typeof st !== "object") return "";
  const parts = [];
  const keys = Object.keys(st);
  for (let i = 0; i < keys.length; i++) {
    const k = keys[i];
    const v = st[k];
    if (v === undefined || v === null) continue;
    const cssKey = k.replace(/([A-Z])/g, "-$1").toLowerCase();
    parts.push(cssKey + ":" + String(v));
  }
  return parts.join(";");
}

function __cutSerializeSvgChild(node) {
  if (node === null || node === undefined || typeof node === "boolean") return "";
  if (typeof node === "string" || typeof node === "number") {
    return __cutEscapeXmlText(node);
  }
  if (Array.isArray(node)) {
    let out = "";
    for (let i = 0; i < node.length; i++) out += __cutSerializeSvgChild(node[i]);
    return out;
  }
  if (node.$$typeof === "cut.element") {
    if (node.type === __cutFragment) {
      return __cutSerializeSvgChild(node._children);
    }
    if (typeof node.type === "function") {
      return __cutSerializeSvgChild(node.type(node.props || {}));
    }
    if (typeof node.type === "string") {
      const tag = node.type;
      const p = node.props || {};
      let attrs = "";
      const keys = Object.keys(p);
      for (let i = 0; i < keys.length; i++) {
        const k = keys[i];
        if (k === "children" || k === "key" || k === "ref" || k === "name") continue;
        const v = p[k];
        if (v === undefined || v === null || typeof v === "function") continue;
        if (k === "style" && typeof v === "object") {
          const css = __cutStyleObjToCss(v);
          if (css) attrs += ' style="' + __cutEscapeXmlAttr(css) + '"';
          continue;
        }
        const attrName = __cutToKebab(k);
        attrs += " " + attrName + '="' + __cutEscapeXmlAttr(v) + '"';
      }
      const inner = __cutSerializeSvgChild(node._children);
      if (!inner) {
        return "<" + tag + attrs + "/>";
      }
      return "<" + tag + attrs + ">" + inner + "</" + tag + ">";
    }
  }
  return "";
}

function __cutParseSvgDim(val) {
  if (typeof val === "number" && Number.isFinite(val) && val > 0) return val;
  if (typeof val === "string") {
    const t = val.trim();
    if (!t.endsWith("%")) {
      const n = parseFloat(t);
      if (Number.isFinite(n) && n > 0) return n;
    }
  }
  return null;
}

function __cutSerializeSvgRoot(el) {
  const p = el.props || {};
  const style = __cutMergePropsStyle(p, null);

  let vbW = null;
  let vbH = null;
  if (typeof p.viewBox === "string") {
    const nums = p.viewBox.trim().split(/[\s,]+/).map(Number);
    if (nums.length === 4 && Number.isFinite(nums[2]) && Number.isFinite(nums[3])) {
      vbW = nums[2];
      vbH = nums[3];
    }
  }

  let intrinsicW = __cutParseSvgDim(style.width) || __cutParseSvgDim(p.width) || vbW;
  let intrinsicH = __cutParseSvgDim(style.height) || __cutParseSvgDim(p.height) || vbH;

  // Mirror JSX width/height props onto layout style when style omits them.
  if (style.width === undefined && p.width !== undefined && p.width !== null) {
    style.width = typeof p.width === "number" ? p.width : String(p.width);
  }
  if (style.height === undefined && p.height !== undefined && p.height !== null) {
    style.height = typeof p.height === "number" ? p.height : String(p.height);
  }

  const resolvedColor = (typeof p.color === "string" && p.color && p.color !== "currentColor")
    ? p.color
    : ((typeof style.color === "string" && style.color && style.color !== "currentColor") ? style.color : null);

  let attrs = ' xmlns="http://www.w3.org/2000/svg"';
  if (resolvedColor) {
    attrs += ' color="' + __cutEscapeXmlAttr(resolvedColor) + '"';
  }
  const keys = Object.keys(p);
  let hasViewBox = false;
  for (let i = 0; i < keys.length; i++) {
    const k = keys[i];
    if (k === "children" || k === "key" || k === "ref" || k === "name" || k === "style" || k === "xmlns" || k === "color") continue;
    const v = p[k];
    if (v === undefined || v === null || typeof v === "function") continue;
    const attrName = __cutToKebab(k);
    if (attrName === "viewBox") hasViewBox = true;
    // Omit percentage width/height from XML when viewBox exists so usvg preserves viewBox aspect ratio.
    if ((attrName === "width" || attrName === "height") && typeof v === "string" && v.trim().endsWith("%") && vbW && vbH) {
      continue;
    }
    const finalVal = (v === "currentColor" && resolvedColor) ? resolvedColor : v;
    attrs += " " + attrName + '="' + __cutEscapeXmlAttr(finalVal) + '"';
  }
  if (!hasViewBox && intrinsicW && intrinsicH) {
    attrs += ' viewBox="0 0 ' + intrinsicW + " " + intrinsicH + '"';
  }
  const inner = __cutSerializeSvgChild(el._children);
  const xml = "<svg" + attrs + ">" + inner + "</svg>";
  const preserveAspect = String(p.preserveAspectRatio || "").trim().toLowerCase() !== "none";

  return {
    kind: "svg",
    tag: "svg",
    name: p.name ? String(p.name) : null,
    style,
    text: null,
    richSpans: [],
    media: null,
    svgDoc: {
      xml,
      width: intrinsicW,
      height: intrinsicH,
      preserveAspect
    },
    canvasOps: [],
    canvasWidth: null,
    canvasHeight: null,
    children: []
  };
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
    const rootComp = mod.RemotionRoot || mod.Root || mod.default || __cutRegisteredRoot;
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
    const rootCandidate = mod.RemotionRoot || mod.Root || mod.default || __cutRegisteredRoot;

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
