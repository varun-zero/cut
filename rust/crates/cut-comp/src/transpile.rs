use crate::error::{CompError, DeterminismWarning, SourceLocation};
use oxc::allocator::Allocator;
use oxc::ast::ast::{
    Declaration, ExportDefaultDeclarationKind, ImportDeclarationSpecifier, ModuleExportName,
    Statement,
};
use oxc::codegen::{Codegen, CodegenOptions};
use oxc::parser::Parser;
use oxc::semantic::SemanticBuilder;
use oxc::span::{GetSpan, SourceType};
use oxc::transformer::{JsxOptions, JsxRuntime, TransformOptions, Transformer};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

/// Owned source map entry mapping generated JS `(dst_line, dst_col)` (0-based) to original TS/TSX
/// `(src_line, src_col)` (0-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMapToken {
    pub dst_line: u32,
    pub dst_col: u32,
    pub src_line: u32,
    pub src_col: u32,
}

/// Owned source map for a single transpiled module.
#[derive(Debug, Clone)]
pub struct SourceMapData {
    pub file: String,
    pub tokens: Vec<SourceMapToken>,
}

impl SourceMapData {
    /// Looks up a 1-based generated `(line, column)` and returns the closest 1-based original
    /// `SourceLocation`.
    pub fn lookup(&self, gen_line_1: u32, gen_col_1: u32) -> SourceLocation {
        let target_line = gen_line_1.saturating_sub(1);
        let target_col = gen_col_1.saturating_sub(1);
        let mut best: Option<&SourceMapToken> = None;

        for tok in &self.tokens {
            if tok.dst_line == target_line {
                if tok.dst_col <= target_col || best.is_none() {
                    best = Some(tok);
                }
            } else if tok.dst_line < target_line
                && best.map(|b| b.dst_line < tok.dst_line).unwrap_or(true)
            {
                best = Some(tok);
            }
        }

        if let Some(tok) = best {
            SourceLocation {
                file: self.file.clone(),
                line: tok.src_line.saturating_add(1),
                column: tok.src_col.saturating_add(1),
            }
        } else {
            SourceLocation {
                file: self.file.clone(),
                line: gen_line_1.max(1),
                column: gen_col_1.max(1),
            }
        }
    }
}

/// Result of transpiling a single `.ts`/`.tsx`/`.js`/`.jsx` file with `oxc`.
#[derive(Debug, Clone)]
pub struct TranspiledModule {
    pub path: String,
    pub js_code: String,
    pub source_map: SourceMapData,
    pub imports: Vec<String>,
    pub resolved_imports: BTreeMap<String, String>,
    pub warnings: Vec<DeterminismWarning>,
}

/// Resolved module graph ready for deterministic execution inside `boa_engine`.
#[derive(Debug, Clone)]
pub struct ModuleBundle {
    pub entry_path: String,
    pub modules: BTreeMap<String, TranspiledModule>,
    pub warnings: Vec<DeterminismWarning>,
}

/// Converts a byte offset in `source` into a 1-based `(line, column)`.
pub fn offset_to_line_col(source: &str, offset: usize) -> (u32, u32) {
    let clamped = offset.min(source.len());
    let mut line = 1u32;
    let mut col = 1u32;
    for (idx, ch) in source.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line = line.saturating_add(1);
            col = 1;
        } else {
            col = col.saturating_add(1);
        }
    }
    (line, col)
}

fn source_type_for_path(path: &str) -> SourceType {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".tsx") {
        SourceType::tsx()
    } else if lower.ends_with(".ts") || lower.ends_with(".mts") || lower.ends_with(".cts") {
        SourceType::ts()
    } else if lower.ends_with(".jsx") {
        SourceType::jsx()
    } else {
        SourceType::mjs()
    }
}

/// Transpiles a single TS/TSX/JS/JSX source string into standard ES2022 JS with classic JSX
/// pragma calls (`__cutCreateElement`, `__cutFragment`) and captures an owned `SourceMapData`.
pub fn transpile_single_module(path: &str, source: &str) -> Result<TranspiledModule, CompError> {
    let warnings = lint_source_determinism(path, source);

    let allocator = Allocator::default();
    let source_type = source_type_for_path(path);
    let parsed = Parser::new(&allocator, source, source_type).parse();

    if !parsed.diagnostics.is_empty() {
        let diag = &parsed.diagnostics[0];
        let byte_offset = diag.labels.first().map(|lbl| lbl.offset()).unwrap_or(0) as usize;
        let (line, column) = offset_to_line_col(source, byte_offset);
        return Err(CompError::Transpile {
            location: SourceLocation {
                file: path.to_string(),
                line,
                column,
            },
            message: diag.message.to_string(),
        });
    }

    let mut program = parsed.program;
    let semantic_ret = SemanticBuilder::new().build(&program);
    let scoping = semantic_ret.semantic.into_scoping();

    let transform_options = TransformOptions {
        jsx: JsxOptions {
            jsx_plugin: true,
            runtime: JsxRuntime::Classic,
            pragma: Some("__cutCreateElement".to_string()),
            pragma_frag: Some("__cutFragment".to_string()),
            pure: false,
            ..JsxOptions::default()
        },
        ..TransformOptions::default()
    };

    let transform_ret = Transformer::new(&allocator, Path::new(path), &transform_options)
        .build_with_scoping(scoping, &mut program);

    if !transform_ret.diagnostics.is_empty() {
        let diag = &transform_ret.diagnostics[0];
        let byte_offset = diag.labels.first().map(|lbl| lbl.offset()).unwrap_or(0) as usize;
        let (line, column) = offset_to_line_col(source, byte_offset);
        return Err(CompError::Transpile {
            location: SourceLocation {
                file: path.to_string(),
                line,
                column,
            },
            message: diag.message.to_string(),
        });
    }

    let codegen_ret = Codegen::new()
        .with_options(CodegenOptions {
            source_map_path: Some(PathBuf::from(path)),
            ..CodegenOptions::default()
        })
        .build(&program);

    let mut tokens = Vec::new();
    if let Some(ref sm) = codegen_ret.map {
        for tok in sm.get_tokens() {
            tokens.push(SourceMapToken {
                dst_line: tok.get_dst_line(),
                dst_col: tok.get_dst_col(),
                src_line: tok.get_src_line(),
                src_col: tok.get_src_col(),
            });
        }
    }

    let (cjs_code, imports) = lower_esm_to_cjs(path, &codegen_ret.code)?;

    Ok(TranspiledModule {
        path: path.to_string(),
        js_code: cjs_code,
        source_map: SourceMapData {
            file: path.to_string(),
            tokens,
        },
        imports,
        resolved_imports: BTreeMap::new(),
        warnings,
    })
}

/// Lowers ES module `import` and `export` declarations in already-transpiled JS into deterministic
/// `__cutRequire(...)` / `exports.*` calls while preserving line count 1:1 for source maps.
fn lower_esm_to_cjs(path: &str, js_code: &str) -> Result<(String, Vec<String>), CompError> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, js_code, SourceType::mjs()).parse();
    if !parsed.diagnostics.is_empty() {
        let diag = &parsed.diagnostics[0];
        let byte_offset = diag.labels.first().map(|lbl| lbl.offset()).unwrap_or(0) as usize;
        let (line, column) = offset_to_line_col(js_code, byte_offset);
        return Err(CompError::Transpile {
            location: SourceLocation {
                file: path.to_string(),
                line,
                column,
            },
            message: diag.message.to_string(),
        });
    }

    let mut imports: Vec<String> = Vec::new();
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut import_counter = 0usize;

    for stmt in &parsed.program.body {
        match stmt {
            Statement::ImportDeclaration(decl) => {
                let spec_str = decl.source.value.as_str().unwrap_or("").to_string();
                imports.push(spec_str.clone());
                let span = decl.span;
                let line_breaks = count_newlines(&js_code[span.start as usize..span.end as usize]);
                let req = format!("__cutRequire({})", serde_json_string(&spec_str));
                let mut lowered = String::new();
                if let Some(ref specifiers) = decl.specifiers {
                    if specifiers.is_empty() {
                        lowered.push_str(&format!("{req};"));
                    } else {
                        let tmp = format!("__cutMod_{import_counter}");
                        import_counter += 1;
                        lowered.push_str(&format!("const {tmp} = {req}; "));
                        for sp in specifiers {
                            match sp {
                                ImportDeclarationSpecifier::ImportDefaultSpecifier(d) => {
                                    let local = d.local.name.as_str();
                                    lowered.push_str(&format!(
                                        "const {local} = ({tmp} && {tmp}.default !== undefined) ? {tmp}.default : {tmp}; "
                                    ));
                                }
                                ImportDeclarationSpecifier::ImportNamespaceSpecifier(ns) => {
                                    let local = ns.local.name.as_str();
                                    lowered.push_str(&format!("const {local} = {tmp}; "));
                                }
                                ImportDeclarationSpecifier::ImportSpecifier(named) => {
                                    let imported = export_name_str(&named.imported);
                                    let local = named.local.name.as_str();
                                    lowered.push_str(&format!(
                                        "const {local} = {tmp}[{}]; ",
                                        serde_json_string(&imported)
                                    ));
                                }
                            }
                        }
                    }
                } else {
                    lowered.push_str(&format!("{req};"));
                }
                for _ in 0..line_breaks {
                    lowered.push('\n');
                }
                replacements.push((span.start as usize, span.end as usize, lowered));
            }
            Statement::ExportDefaultDeclaration(decl) => {
                let span = decl.span;
                let inner_span = decl.declaration.span();
                let inner_text = &js_code[inner_span.start as usize..inner_span.end as usize];
                let lowered = match &decl.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                        if let Some(ref id) = f.id {
                            let name = id.name.as_str();
                            format!("{inner_text}; exports.default = {name};")
                        } else {
                            format!("exports.default = ({inner_text});")
                        }
                    }
                    ExportDefaultDeclarationKind::ClassDeclaration(c) => {
                        if let Some(ref id) = c.id {
                            let name = id.name.as_str();
                            format!("{inner_text}; exports.default = {name};")
                        } else {
                            format!("exports.default = ({inner_text});")
                        }
                    }
                    _ => format!("exports.default = ({inner_text});"),
                };
                let orig_lines = count_newlines(&js_code[span.start as usize..span.end as usize]);
                let new_lines = count_newlines(&lowered);
                let mut padded = lowered;
                for _ in new_lines..orig_lines {
                    padded.push('\n');
                }
                replacements.push((span.start as usize, span.end as usize, padded));
            }
            Statement::ExportDeclaration(decl) => {
                let span = decl.span;
                let orig_lines = count_newlines(&js_code[span.start as usize..span.end as usize]);
                let d_span = decl.declaration.span();
                let d_text = &js_code[d_span.start as usize..d_span.end as usize];
                let mut lowered = String::new();
                lowered.push_str(d_text);
                if !d_text.trim_end().ends_with(';') && !d_text.trim_end().ends_with('}') {
                    lowered.push(';');
                }
                lowered.push(' ');
                for name in collect_declaration_names(&decl.declaration) {
                    lowered.push_str(&format!("exports[{}] = {name}; ", serde_json_string(&name)));
                }
                let new_lines = count_newlines(&lowered);
                for _ in new_lines..orig_lines {
                    lowered.push('\n');
                }
                replacements.push((span.start as usize, span.end as usize, lowered));
            }
            Statement::ExportNamedDeclaration(decl) => {
                let span = decl.span;
                let orig_lines = count_newlines(&js_code[span.start as usize..span.end as usize]);
                let mut lowered = String::new();
                for sp in &decl.specifiers {
                    let local = export_name_str(&sp.local);
                    let exported = export_name_str(&sp.exported);
                    lowered.push_str(&format!(
                        "exports[{}] = {local}; ",
                        serde_json_string(&exported)
                    ));
                }
                let new_lines = count_newlines(&lowered);
                for _ in new_lines..orig_lines {
                    lowered.push('\n');
                }
                replacements.push((span.start as usize, span.end as usize, lowered));
            }
            Statement::ExportFromDeclaration(decl) => {
                let span = decl.span;
                let orig_lines = count_newlines(&js_code[span.start as usize..span.end as usize]);
                let spec_str = decl.source.value.as_str().unwrap_or("").to_string();
                imports.push(spec_str.clone());
                let tmp = format!("__cutReexp_{import_counter}");
                import_counter += 1;
                let mut lowered = format!(
                    "const {tmp} = __cutRequire({}); ",
                    serde_json_string(&spec_str)
                );
                for sp in &decl.specifiers {
                    let local = export_name_str(&sp.local);
                    let exported = export_name_str(&sp.exported);
                    lowered.push_str(&format!(
                        "exports[{}] = {tmp}[{}]; ",
                        serde_json_string(&exported),
                        serde_json_string(&local)
                    ));
                }
                let new_lines = count_newlines(&lowered);
                for _ in new_lines..orig_lines {
                    lowered.push('\n');
                }
                replacements.push((span.start as usize, span.end as usize, lowered));
            }
            Statement::ExportAllDeclaration(decl) => {
                let span = decl.span;
                let spec_str = decl.source.value.as_str().unwrap_or("").to_string();
                imports.push(spec_str.clone());
                let orig_lines = count_newlines(&js_code[span.start as usize..span.end as usize]);
                let mut lowered = if let Some(ref exported) = decl.exported {
                    let name = export_name_str(exported);
                    format!(
                        "exports[{}] = __cutRequire({});",
                        serde_json_string(&name),
                        serde_json_string(&spec_str)
                    )
                } else {
                    format!(
                        "Object.assign(exports, __cutRequire({}));",
                        serde_json_string(&spec_str)
                    )
                };
                for _ in 0..orig_lines {
                    lowered.push('\n');
                }
                replacements.push((span.start as usize, span.end as usize, lowered));
            }
            _ => {}
        }
    }

    let mut out = js_code.to_string();
    replacements.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (start, end, rep) in replacements {
        if start <= end && end <= out.len() {
            out.replace_range(start..end, &rep);
        }
    }

    Ok((out, imports))
}

fn collect_declaration_names(decl: &Declaration<'_>) -> Vec<String> {
    let mut names = Vec::new();
    match decl {
        Declaration::VariableDeclaration(var_decl) => {
            for declarator in &var_decl.declarations {
                collect_binding_pattern_names(&declarator.id, &mut names);
            }
        }
        Declaration::FunctionDeclaration(f) => {
            if let Some(ref id) = f.id {
                names.push(id.name.as_str().to_string());
            }
        }
        Declaration::ClassDeclaration(c) => {
            if let Some(ref id) = c.id {
                names.push(id.name.as_str().to_string());
            }
        }
        _ => {}
    }
    names
}

fn collect_binding_pattern_names(pat: &oxc::ast::ast::BindingPattern<'_>, out: &mut Vec<String>) {
    match pat {
        oxc::ast::ast::BindingPattern::BindingIdentifier(id) => {
            out.push(id.name.as_str().to_string());
        }
        oxc::ast::ast::BindingPattern::ObjectPattern(obj) => {
            for prop in &obj.properties {
                collect_binding_pattern_names(&prop.value, out);
            }
            if let Some(ref rest) = obj.rest {
                collect_binding_pattern_names(&rest.argument, out);
            }
        }
        oxc::ast::ast::BindingPattern::ArrayPattern(arr) => {
            for elem in arr.elements.iter().flatten() {
                collect_binding_pattern_names(elem, out);
            }
            if let Some(ref rest) = arr.rest {
                collect_binding_pattern_names(&rest.argument, out);
            }
        }
        oxc::ast::ast::BindingPattern::AssignmentPattern(assign) => {
            collect_binding_pattern_names(&assign.left, out);
        }
    }
}

fn export_name_str(name: &ModuleExportName<'_>) -> String {
    match name {
        ModuleExportName::IdentifierName(id) => id.name.as_str().to_string(),
        ModuleExportName::IdentifierReference(id) => id.name.as_str().to_string(),
        ModuleExportName::StringLiteral(s) => s.value.as_str().unwrap_or("").to_string(),
    }
}

fn count_newlines(s: &str) -> usize {
    s.bytes().filter(|&b| b == b'\n').count()
}

fn serde_json_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

/// Static determinism linter scanning TS/TSX/JS source outside comments and string literals for
/// `Date.now`, `new Date`, `Math.random`, `performance.now`, and unsandboxed `fetch(`.
pub fn lint_source_determinism(path: &str, source: &str) -> Vec<DeterminismWarning> {
    let stripped = strip_comments_and_strings(source);
    let mut warnings = Vec::new();
    let patterns: &[(&str, &str, &str)] = &[
        (
            "Date.now",
            "NONDETERMINISTIC_DATE",
            "Avoid Date.now() inside compositions; derive time from useCurrentFrame() and fps.",
        ),
        (
            "new Date",
            "NONDETERMINISTIC_DATE",
            "Avoid new Date() inside compositions; pass deterministic timestamps via props.",
        ),
        (
            "Math.random",
            "NONDETERMINISTIC_RANDOM",
            "Avoid Math.random() inside compositions; use random(seed) for deterministic output.",
        ),
        (
            "performance.now",
            "NONDETERMINISTIC_CLOCK",
            "Avoid performance.now() inside compositions; use frame-based timing.",
        ),
        (
            "fetch(",
            "UNSANDBOXED_FETCH",
            "Unsandboxed network fetch() is disallowed during deterministic frame rendering; prefetch assets via staticFile() or AssetPrefetchCache.",
        ),
    ];

    for (needle, code, message) in patterns {
        let mut start = 0usize;
        while let Some(rel) = stripped[start..].find(needle) {
            let abs = start + rel;
            let prev_ok = abs == 0 || !is_ident_char(stripped.as_bytes()[abs - 1]);
            if prev_ok {
                let (line, column) = offset_to_line_col(source, abs);
                warnings.push(DeterminismWarning {
                    location: SourceLocation {
                        file: path.to_string(),
                        line,
                        column,
                    },
                    code: (*code).to_string(),
                    message: (*message).to_string(),
                });
            }
            start = abs + needle.len();
        }
    }

    warnings.sort_by_key(|w| (w.location.line, w.location.column));
    warnings
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b == b'.'
}

/// Replaces comments and string literal interiors with spaces (preserving byte offsets & newlines)
/// so static pattern checks never false-positive on comments or strings.
fn strip_comments_and_strings(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            out.push(b' ');
            out.push(b' ');
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                out.push(b' ');
                i += 1;
            }
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            out.push(b' ');
            out.push(b' ');
            i += 2;
            while i < bytes.len() {
                if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                    out.push(b' ');
                    out.push(b' ');
                    i += 2;
                    break;
                }
                out.push(if bytes[i] == b'\n' { b'\n' } else { b' ' });
                i += 1;
            }
        } else if b == b'\'' || b == b'"' || b == b'`' {
            let quote = b;
            out.push(b' ');
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                if c == b'\\' && i + 1 < bytes.len() {
                    out.push(b' ');
                    out.push(if bytes[i + 1] == b'\n' { b'\n' } else { b' ' });
                    i += 2;
                    continue;
                }
                if c == quote {
                    out.push(b' ');
                    i += 1;
                    break;
                }
                out.push(if c == b'\n' { b'\n' } else { b' ' });
                i += 1;
            }
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Resolves and transpiles an entry module plus all local relative ES module dependencies from
/// `virtual_files` and/or an optional filesystem `root_dir`.
pub fn compile_module_bundle(
    entry_path: &str,
    virtual_files: &BTreeMap<String, String>,
    root_dir: Option<&Path>,
) -> Result<ModuleBundle, CompError> {
    let norm_entry = normalize_virtual_path(entry_path);
    let mut normalized_virtual: BTreeMap<String, String> = BTreeMap::new();
    for (k, v) in virtual_files {
        normalized_virtual.insert(normalize_virtual_path(k), v.clone());
    }

    let mut ctx = ResolveContext {
        virtual_files: &normalized_virtual,
        root_dir,
        visiting: Vec::new(),
        visited: BTreeSet::new(),
        modules: BTreeMap::new(),
        disk_paths: BTreeMap::new(),
        warnings: Vec::new(),
    };

    ctx.resolve(&norm_entry, "<entry>", None)?;

    Ok(ModuleBundle {
        entry_path: norm_entry,
        modules: ctx.modules,
        warnings: ctx.warnings,
    })
}

struct ResolveContext<'a> {
    virtual_files: &'a BTreeMap<String, String>,
    root_dir: Option<&'a Path>,
    visiting: Vec<String>,
    visited: BTreeSet<String>,
    modules: BTreeMap<String, TranspiledModule>,
    disk_paths: BTreeMap<String, PathBuf>,
    warnings: Vec<DeterminismWarning>,
}

impl ResolveContext<'_> {
    fn resolve(
        &mut self,
        target_path: &str,
        from_file: &str,
        explicit_disk: Option<PathBuf>,
    ) -> Result<String, CompError> {
        if self.visited.contains(target_path) {
            return Ok(target_path.to_string());
        }
        if let Some(pos) = self.visiting.iter().position(|p| p == target_path) {
            let mut cycle_chain = self.visiting[pos..].to_vec();
            cycle_chain.push(target_path.to_string());
            return Err(CompError::CircularImport {
                cycle: cycle_chain.join(" -> "),
            });
        }

        let (resolved_key, source, resolved_disk) = if let Some(disk_path) = explicit_disk {
            let src = std::fs::read_to_string(&disk_path).map_err(|_| CompError::ModuleNotFound {
                specifier: target_path.to_string(),
                from_file: from_file.to_string(),
            })?;
            (target_path.to_string(), src, Some(disk_path))
        } else {
            load_module_source(target_path, self.virtual_files, self.root_dir).ok_or_else(|| {
                CompError::ModuleNotFound {
                    specifier: target_path.to_string(),
                    from_file: from_file.to_string(),
                }
            })?
        };

        if let Some(pos) = self.visiting.iter().position(|p| p == &resolved_key) {
            let mut cycle_chain = self.visiting[pos..].to_vec();
            cycle_chain.push(resolved_key);
            return Err(CompError::CircularImport {
                cycle: cycle_chain.join(" -> "),
            });
        }

        if self.visited.contains(&resolved_key) {
            return Ok(resolved_key);
        }
        if let Some(dp) = resolved_disk {
            self.disk_paths.insert(resolved_key.clone(), dp);
        }
        self.visiting.push(resolved_key.clone());

        let transpiled = transpile_single_module(&resolved_key, &source)?;
        self.warnings.extend(transpiled.warnings.iter().cloned());

        let dep_specs = transpiled.imports.clone();
        self.modules.insert(resolved_key.clone(), transpiled);

        let mut dep_map: BTreeMap<String, String> = BTreeMap::new();
        for spec in dep_specs {
            if is_builtin_specifier(&spec) {
                continue;
            }
            if spec.starts_with("./") || spec.starts_with("../") || spec.starts_with('/') {
                let joined = join_relative_module(&resolved_key, &spec);
                let rel_disk = self
                    .disk_paths
                    .get(&resolved_key)
                    .and_then(|parent_disk| resolve_relative_disk_file(parent_disk, &spec));
                let dep_key = self.resolve(&joined, &resolved_key, rel_disk)?;
                dep_map.insert(spec, dep_key);
            } else if let Some((nm_key, nm_disk)) = resolve_node_module_target(
                &spec,
                &resolved_key,
                self.virtual_files,
                self.root_dir,
                self.disk_paths.get(&resolved_key).map(PathBuf::as_path),
            ) {
                let dep_key = self.resolve(&nm_key, &resolved_key, nm_disk)?;
                dep_map.insert(spec, dep_key);
            } else {
                return Err(CompError::ModuleNotFound {
                    specifier: spec,
                    from_file: resolved_key.clone(),
                });
            }
        }

        if let Some(m) = self.modules.get_mut(&resolved_key) {
            m.resolved_imports = dep_map;
        }

        self.visiting.pop();
        self.visited.insert(resolved_key.clone());
        Ok(resolved_key)
    }
}

pub fn is_builtin_specifier(spec: &str) -> bool {
    if spec.starts_with("@remotion/google-fonts/") {
        return true;
    }
    matches!(
        spec,
        "remotion"
            | "cut"
            | "react"
            | "react/jsx-runtime"
            | "lucide-react"
            | "clsx"
            | "tailwind-merge"
            | "class-variance-authority"
            | "@remotion/transitions"
            | "@remotion/transitions/fade"
            | "@remotion/transitions/slide"
            | "@remotion/transitions/wipe"
            | "@remotion/transitions/flip"
            | "@remotion/transitions/clock-wipe"
            | "@remotion/transitions/iris"
            | "@remotion/transitions/cube"
            | "@remotion/transitions/none"
            | "@remotion/shapes"
            | "@remotion/paths"
            | "@remotion/noise"
            | "@remotion/motion-blur"
            | "@remotion/animation-utils"
            | "@remotion/layout-utils"
            | "@remotion/media-utils"
            | "@remotion/media"
            | "@remotion/gif"
            | "@remotion/lottie"
            | "@remotion/preload"
            | "@remotion/tailwind"
            | "@remotion/tailwind-v4"
            | "@remotion/zod-types"
            | "@remotion/captions"
            | "@remotion/google-fonts"
            | "@remotion/three"
            | "@remotion/light-leaks"
            | "@remotion/sfx"
            | "cut/transitions"
            | "cut/shapes"
            | "cut/paths"
            | "cut/noise"
            | "cut/motion-blur"
            | "cut/animation-utils"
            | "cut/layout-utils"
            | "cut/media-utils"
            | "cut/captions"
            | "cut/fonts"
            | "cut/three"
            | "cut/light-leaks"
            | "cut/sfx"
            | "cut/fx"
            | "cut/gif"
            | "cut/lottie"
    )
}

pub fn resolve_import_key(
    from_module: &str,
    specifier: &str,
    modules: &BTreeMap<String, TranspiledModule>,
) -> Option<String> {
    if let Some(m) = modules.get(from_module) {
        if let Some(exact) = m.resolved_imports.get(specifier) {
            return Some(exact.clone());
        }
    }
    if specifier.starts_with("./") || specifier.starts_with("../") || specifier.starts_with('/') {
        let base = join_relative_module(from_module, specifier);
        return candidate_paths(&base)
            .into_iter()
            .find(|cand| modules.contains_key(cand));
    }
    let nm_base = format!("node_modules/{specifier}");
    candidate_paths(&nm_base)
        .into_iter()
        .find(|cand| modules.contains_key(cand))
}

fn load_module_source(
    requested: &str,
    virtual_files: &BTreeMap<String, String>,
    root_dir: Option<&Path>,
) -> Option<(String, String, Option<PathBuf>)> {
    for cand in candidate_paths(requested) {
        if let Some(src) = virtual_files.get(&cand) {
            return Some((cand, src.clone(), None));
        }
    }
    if let Some(root) = root_dir {
        for cand in candidate_paths(requested) {
            let disk = root.join(&cand);
            if disk.is_file() {
                if let Ok(src) = std::fs::read_to_string(&disk) {
                    return Some((cand, src, Some(disk)));
                }
            }
        }
    }
    None
}

fn split_bare_specifier(spec: &str) -> (&str, Option<&str>) {
    if let Some(rest) = spec.strip_prefix('@') {
        let mut parts = rest.splitn(3, '/');
        let scope = parts.next().unwrap_or("");
        let name = parts.next().unwrap_or("");
        let sub = parts.next();
        let pkg_len = 1 + scope.len() + if name.is_empty() { 0 } else { 1 + name.len() };
        (&spec[..pkg_len], sub.filter(|s| !s.is_empty()))
    } else if let Some((pkg, sub)) = spec.split_once('/') {
        (pkg, if sub.is_empty() { None } else { Some(sub) })
    } else {
        (spec, None)
    }
}

fn extract_pkg_entry_from_json(pkg_json_str: &str, subpath: Option<&str>) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(pkg_json_str).ok()?;
    let pick_export_target = |v: &serde_json::Value| -> Option<String> {
        if let Some(s) = v.as_str() {
            return Some(s.to_string());
        }
        if let Some(obj) = v.as_object() {
            for key in ["import", "module", "browser", "default", "require"] {
                if let Some(child) = obj.get(key) {
                    if let Some(s) = child.as_str() {
                        return Some(s.to_string());
                    }
                    if let Some(nested) = child
                        .as_object()
                        .and_then(|o| o.get("default").or_else(|| o.get("import")))
                        .and_then(serde_json::Value::as_str)
                    {
                        return Some(nested.to_string());
                    }
                }
            }
        }
        None
    };

    if let Some(exports) = val.get("exports") {
        let export_key = match subpath {
            Some(sub) => format!("./{sub}"),
            None => ".".to_string(),
        };
        if let Some(entry) = exports.as_object().and_then(|o| o.get(&export_key)) {
            if let Some(target) = pick_export_target(entry) {
                return Some(target);
            }
        }
        if subpath.is_none() {
            if let Some(target) = pick_export_target(exports) {
                return Some(target);
            }
        }
    }

    if subpath.is_none() {
        for field in ["module", "main"] {
            if let Some(s) = val.get(field).and_then(serde_json::Value::as_str) {
                if !s.trim().is_empty() {
                    return Some(s.to_string());
                }
            }
        }
    }
    None
}

fn resolve_relative_disk_file(from_disk: &Path, specifier: &str) -> Option<PathBuf> {
    let parent = from_disk.parent()?;
    let joined = parent.join(specifier);
    if joined.is_file() {
        return Some(joined);
    }
    for ext in ["tsx", "ts", "jsx", "js", "mjs"] {
        let with_ext = PathBuf::from(format!("{}.{ext}", joined.display()));
        if with_ext.is_file() {
            return Some(with_ext);
        }
    }
    for idx in [
        "index.tsx",
        "index.ts",
        "index.jsx",
        "index.js",
        "index.mjs",
    ] {
        let idx_path = joined.join(idx);
        if idx_path.is_file() {
            return Some(idx_path);
        }
    }
    None
}

fn resolve_disk_candidate_in_dir(pkg_dir: &Path, rel: &str) -> Option<(String, PathBuf)> {
    for cand in candidate_paths(rel) {
        let disk = pkg_dir.join(&cand);
        if disk.is_file() {
            return Some((cand, disk));
        }
    }
    None
}

fn resolve_node_module_target(
    specifier: &str,
    from_file: &str,
    virtual_files: &BTreeMap<String, String>,
    root_dir: Option<&Path>,
    from_disk: Option<&Path>,
) -> Option<(String, Option<PathBuf>)> {
    let (pkg_name, subpath) = split_bare_specifier(specifier);

    // 1. Check virtual_files under node_modules/<specifier> or package.json entry.
    let v_pkg_json_key = normalize_virtual_path(&format!("node_modules/{pkg_name}/package.json"));
    if let Some(pkg_json) = virtual_files.get(&v_pkg_json_key) {
        if let Some(entry_rel) = extract_pkg_entry_from_json(pkg_json, subpath) {
            let full_rel = normalize_virtual_path(&format!("node_modules/{pkg_name}/{entry_rel}"));
            for cand in candidate_paths(&full_rel) {
                if virtual_files.contains_key(&cand) {
                    return Some((cand, None));
                }
            }
        }
    }
    let v_direct = normalize_virtual_path(&format!("node_modules/{specifier}"));
    for cand in candidate_paths(&v_direct) {
        if virtual_files.contains_key(&cand) {
            return Some((cand, None));
        }
    }

    // 2. Walk ancestor directories on disk searching for node_modules/<pkg_name>.
    let mut start_dirs: Vec<PathBuf> = Vec::new();
    if let Some(fd) = from_disk.and_then(Path::parent) {
        start_dirs.push(fd.to_path_buf());
    }
    if let Some(root) = root_dir {
        let from_parent = Path::new(from_file)
            .parent()
            .map(|p| root.join(p))
            .unwrap_or_else(|| root.to_path_buf());
        if !start_dirs.contains(&from_parent) {
            start_dirs.push(from_parent);
        }
        if !start_dirs.contains(&root.to_path_buf()) {
            start_dirs.push(root.to_path_buf());
        }
    }

    for start in start_dirs {
        let mut cur: Option<&Path> = Some(start.as_path());
        let mut depth = 0usize;
        while let Some(dir) = cur {
            if depth > 6 {
                break;
            }
            let pkg_dir = dir.join("node_modules").join(pkg_name);
            if pkg_dir.is_dir() {
                let pkg_json_path = pkg_dir.join("package.json");
                if pkg_json_path.is_file() {
                    if let Ok(pkg_json) = std::fs::read_to_string(&pkg_json_path) {
                        if let Some(entry_rel) = extract_pkg_entry_from_json(&pkg_json, subpath) {
                            if let Some((cand, disk)) =
                                resolve_disk_candidate_in_dir(&pkg_dir, &entry_rel)
                            {
                                let key =
                                    normalize_virtual_path(&format!("node_modules/{pkg_name}/{cand}"));
                                return Some((key, Some(disk)));
                            }
                        }
                    }
                }
                let fallback_rel = subpath.unwrap_or("index");
                if let Some((cand, disk)) = resolve_disk_candidate_in_dir(&pkg_dir, fallback_rel) {
                    let key = normalize_virtual_path(&format!("node_modules/{pkg_name}/{cand}"));
                    return Some((key, Some(disk)));
                }
            }
            cur = dir.parent();
            depth += 1;
        }
    }

    None
}

fn candidate_paths(base: &str) -> Vec<String> {
    let norm = normalize_virtual_path(base);
    let mut out = vec![norm.clone()];
    for ext in [".tsx", ".ts", ".jsx", ".js", ".mjs"] {
        out.push(format!("{norm}{ext}"));
    }
    for idx in [
        "/index.tsx",
        "/index.ts",
        "/index.jsx",
        "/index.js",
        "/index.mjs",
    ] {
        out.push(format!("{norm}{idx}"));
    }
    out
}

pub fn normalize_virtual_path(raw: &str) -> String {
    let p = Path::new(raw.trim().trim_start_matches("./"));
    let mut parts: Vec<String> = Vec::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => parts.push(seg.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop();
            }
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    parts.join("/")
}

fn join_relative_module(from_file: &str, specifier: &str) -> String {
    if let Some(abs) = specifier.strip_prefix('/') {
        return normalize_virtual_path(abs);
    }
    let parent = Path::new(from_file)
        .parent()
        .unwrap_or_else(|| Path::new(""));
    let combined = parent.join(specifier);
    normalize_virtual_path(&combined.to_string_lossy())
}
