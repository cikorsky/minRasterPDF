use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use minrasterpdf_core::{
    compress_pdf, default_output_path, default_output_path_with_suffix, find_pdfium_library,
    inspect_pdf_meta_with_password, lock_pdfium, render_compare_pair_with_password,
    renderer::get_pdfium, CompressConfig, CoreError, MaskCodecType, ModeType, PresetType, TocItem,
    WatermarkDensity, WatermarkMode, WatermarkStrength,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::error::IpcError;

pub struct AppState {
    pub cancel_flag: Arc<AtomicBool>,
    pub running: Arc<AtomicBool>,
    pub allowed_compare_pairs: Mutex<HashSet<(PathBuf, PathBuf)>>,
    pub allowed_output_files: Mutex<HashSet<PathBuf>>,
    pub session_passwords: Mutex<HashMap<PathBuf, String>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            cancel_flag: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
            allowed_compare_pairs: Mutex::new(HashSet::new()),
            allowed_output_files: Mutex::new(HashSet::new()),
            session_passwords: Mutex::new(HashMap::new()),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorStatus {
    pub pdfium_ready: bool,
    pub pdfium_path: Option<String>,
    pub cpu_threads: usize,
    pub version: &'static str,
    pub jbig2_available: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PdfInspectItem {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub page_count: usize,
    pub bookmark_count: usize,
    pub recommended_mode: String,
    pub is_vector_source: bool,
    pub suggested_output: String,
    pub relative_subpath: Option<String>,
    pub needs_password: bool,
    pub error: Option<IpcError>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BatchTaskInput {
    pub id: String,
    pub input_path: String,
    pub output_path: Option<String>,
    pub mode_override: Option<ModeType>,
    pub password: Option<String>,
    pub relative_subpath: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BatchCompressRequest {
    pub tasks: Vec<BatchTaskInput>,
    pub output_dir: Option<String>,
    pub mode: ModeType,
    pub preset: PresetType,
    pub mask_codec: MaskCodecType,
    pub keep_bookmarks: bool,
    pub watermark: Option<String>,
    #[serde(default)]
    pub watermark_mode: WatermarkMode,
    #[serde(default)]
    pub watermark_strength: WatermarkStrength,
    #[serde(default)]
    pub watermark_density: WatermarkDensity,
    pub output_suffix: Option<String>,
    #[serde(default)]
    pub preserve_dir_tree: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchEventPayload {
    pub task_id: String,
    pub kind: &'static str, // "progress" | "done" | "error" | "cancelled" | "batch_finished"
    pub completed: usize,
    pub total: usize,
    pub route: Option<String>,
    pub output_path: Option<String>,
    pub output_bytes: Option<u64>,
    pub orig_bytes: Option<u64>,
    pub avg_kb_per_page: Option<f64>,
    pub is_vector_source: Option<bool>,
    pub font_objects_count: Option<usize>,
    pub extracted_text_chars: Option<usize>,
    pub bookmarks_preserved: Option<usize>,
    pub elapsed_sec: Option<f64>,
    pub error: Option<IpcError>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComparePreviewResponse {
    pub page_1based: usize,
    pub total_pages: usize,
    pub width: u32,
    pub height: u32,
    pub ssim2: f64,
    pub font_objects_count: usize,
    pub extracted_text_chars: usize,
    pub bookmarks: Vec<TocItem>,
    pub orig_data_url: String,
    pub comp_data_url: String,
}

#[derive(Debug, Clone, Serialize)]
struct CompareBinaryMeta {
    page_1based: usize,
    total_pages: usize,
    width: u32,
    height: u32,
    ssim2: f64,
    font_objects_count: usize,
    extracted_text_chars: usize,
    bookmarks: Vec<TocItem>,
}

pub fn validate_pdf_input(raw: &str) -> Result<PathBuf, IpcError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(IpcError::new("INVALID_PATH", "Empty file path"));
    }
    let p = PathBuf::from(trimmed);
    let canon = p
        .canonicalize()
        .map_err(|_| IpcError::new("INVALID_PATH", format!("File does not exist: {trimmed}")))?;
    if !canon.is_file() {
        return Err(IpcError::new("INVALID_PATH", "Path is not a regular file"));
    }
    let is_pdf = canon
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false);
    if !is_pdf {
        return Err(IpcError::new(
            "INVALID_PATH",
            "Only .pdf files are supported",
        ));
    }
    Ok(canon)
}

fn sanitize_relative_parent(rel: Option<&str>) -> Option<PathBuf> {
    let rel_str = rel?.trim();
    if rel_str.is_empty() {
        return None;
    }
    let p = Path::new(rel_str);
    let parent = p.parent()?;
    let mut clean = PathBuf::new();
    for comp in parent.components() {
        if let Component::Normal(seg) = comp {
            clean.push(seg);
        }
    }
    if clean.as_os_str().is_empty() {
        None
    } else {
        Some(clean)
    }
}

pub fn resolve_and_validate_output_with_options(
    input_canon: &Path,
    explicit_out: Option<&str>,
    out_dir: Option<&Path>,
    suffix: &str,
    relative_subpath: Option<&str>,
    preserve_dir_tree: bool,
    all_inputs: &[PathBuf],
) -> Result<PathBuf, IpcError> {
    let raw_out = match explicit_out {
        Some(s) if !s.trim().is_empty() => PathBuf::from(s.trim()),
        _ => {
            let effective_dir = if preserve_dir_tree {
                match (out_dir, sanitize_relative_parent(relative_subpath)) {
                    (Some(base), Some(sub)) => Some(base.join(sub)),
                    (Some(base), None) => Some(base.to_path_buf()),
                    (None, _) => None,
                }
            } else {
                out_dir.map(|p| p.to_path_buf())
            };
            default_output_path_with_suffix(input_canon, effective_dir.as_deref(), suffix)
        }
    };
    let out_abs = if raw_out.is_absolute() {
        raw_out
    } else {
        std::env::current_dir()
            .map_err(|e| IpcError::new("IO_ERROR", e.to_string()))?
            .join(raw_out)
    };
    let out_canon = out_abs.canonicalize().unwrap_or(out_abs);
    if all_inputs.iter().any(|src| src == &out_canon) || out_canon == input_canon {
        return Err(IpcError::new(
            "UNSAFE_OUTPUT_PATH",
            "Output path cannot overwrite a source PDF file",
        ));
    }
    let is_pdf = out_canon
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false);
    if !is_pdf {
        return Err(IpcError::new(
            "INVALID_PATH",
            "Output path must end with .pdf",
        ));
    }
    Ok(out_canon)
}

#[cfg(test)]
pub fn resolve_and_validate_output(
    input_canon: &Path,
    explicit_out: Option<&str>,
    out_dir: Option<&Path>,
    all_inputs: &[PathBuf],
) -> Result<PathBuf, IpcError> {
    resolve_and_validate_output_with_options(
        input_canon,
        explicit_out,
        out_dir,
        "_minraster",
        None,
        false,
        all_inputs,
    )
}

pub fn check_compare_pair_allowed(
    allowed: &HashSet<(PathBuf, PathBuf)>,
    orig: &Path,
    comp: &Path,
) -> Result<(PathBuf, PathBuf), IpcError> {
    let o = orig
        .canonicalize()
        .map_err(|_| IpcError::new("INVALID_PATH", "Original PDF missing"))?;
    let c = comp
        .canonicalize()
        .map_err(|_| IpcError::new("INVALID_PATH", "Compressed PDF missing"))?;
    if !allowed.contains(&(o.clone(), c.clone())) {
        return Err(IpcError::new(
            "UNAUTHORIZED_COMPARE_PATH",
            "Comparison preview is restricted to completed session outputs",
        ));
    }
    Ok((o, c))
}

#[tauri::command]
pub fn doctor_status() -> DoctorStatus {
    let lib = find_pdfium_library();
    let pdfium_ready = get_pdfium().is_ok();
    let cpu_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let jbig2_available = minrasterpdf_core::encoders::find_jbig2_bin().is_some();
    DoctorStatus {
        pdfium_ready,
        pdfium_path: lib.map(|p| p.display().to_string()),
        cpu_threads,
        version: env!("CARGO_PKG_VERSION"),
        jbig2_available,
    }
}

fn collect_pdfs_in_dir(
    root: &Path,
    dir: &Path,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<(PathBuf, Option<PathBuf>)>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs = Vec::new();
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let hidden = p
            .file_name()
            .and_then(|s| s.to_str())
            .map(|n| n.starts_with('.'))
            .unwrap_or(false);
        if hidden {
            continue;
        }
        if p.is_dir() {
            subdirs.push(p);
        } else if p.is_file() {
            files.push(p);
        }
    }
    files.sort();
    subdirs.sort();
    for file in files {
        if out.len() >= 200 {
            return;
        }
        let is_pdf = file
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false);
        if is_pdf {
            if let Ok(canon) = file.canonicalize() {
                if seen.insert(canon.clone()) {
                    let rel = canon.strip_prefix(root).ok().map(|r| r.to_path_buf());
                    out.push((canon, rel));
                }
            }
        }
    }
    for sub in subdirs {
        if out.len() >= 200 {
            return;
        }
        collect_pdfs_in_dir(root, &sub, seen, out);
    }
}

pub fn collect_pdf_inputs_with_rel(
    raw_paths: &[String],
) -> Result<Vec<(PathBuf, Option<PathBuf>)>, IpcError> {
    if raw_paths.is_empty() {
        return Err(IpcError::new("INVALID_PATH", "No paths provided"));
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in raw_paths {
        if out.len() >= 200 {
            return Err(IpcError::new(
                "TOO_MANY_FILES",
                "Maximum 200 PDFs per batch",
            ));
        }
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(canon) = PathBuf::from(trimmed).canonicalize() else {
            continue;
        };
        if canon.is_dir() {
            collect_pdfs_in_dir(&canon, &canon, &mut seen, &mut out);
        } else if canon.is_file() {
            let is_pdf = canon
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("pdf"))
                .unwrap_or(false);
            if is_pdf && seen.insert(canon.clone()) {
                out.push((canon, None));
            }
        }
    }
    if out.is_empty() {
        return Err(IpcError::new(
            "INVALID_PATH",
            "No valid .pdf files found in the selected items",
        ));
    }
    if out.len() > 200 {
        out.truncate(200);
    }
    Ok(out)
}

#[cfg(test)]
pub fn collect_pdf_inputs(raw_paths: &[String]) -> Result<Vec<PathBuf>, IpcError> {
    Ok(collect_pdf_inputs_with_rel(raw_paths)?
        .into_iter()
        .map(|(p, _)| p)
        .collect())
}

#[tauri::command]
pub async fn inspect_pdfs(
    paths: Vec<String>,
    passwords: Option<HashMap<String, String>>,
) -> Result<Vec<PdfInspectItem>, IpcError> {
    tauri::async_runtime::spawn_blocking(move || {
        let pdf_paths = collect_pdf_inputs_with_rel(&paths)?;
        let pdfium = get_pdfium().map_err(IpcError::from)?;
        let _guard = lock_pdfium();
        let pwd_map = passwords.unwrap_or_default();
        let mut results = Vec::with_capacity(pdf_paths.len());

        for (canon, rel_opt) in pdf_paths {
            let path_str = canon.display().to_string();
            let file_name = canon
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("document.pdf")
                .to_string();
            let size_bytes = std::fs::metadata(&canon).map(|m| m.len()).unwrap_or(0);
            let suggested_output = default_output_path(&canon, None).display().to_string();
            let rel_str = rel_opt.map(|r| r.display().to_string());
            let pwd = pwd_map.get(&path_str).map(String::as_str);

            match inspect_pdf_meta_with_password(pdfium, &canon, pwd) {
                Ok(meta) => {
                    let recommended_mode = if meta.sample_landscape_ratio >= 0.5 {
                        "ppt-adaptive".to_string()
                    } else {
                        "doc-mrc".to_string()
                    };
                    results.push(PdfInspectItem {
                        path: path_str,
                        file_name,
                        size_bytes,
                        page_count: meta.page_count,
                        bookmark_count: meta.bookmark_count,
                        recommended_mode,
                        is_vector_source: meta.is_vector_source,
                        suggested_output,
                        relative_subpath: rel_str,
                        needs_password: false,
                        error: None,
                    });
                }
                Err(CoreError::PasswordRequired(_)) => {
                    results.push(PdfInspectItem {
                        path: path_str,
                        file_name,
                        size_bytes,
                        page_count: 0,
                        bookmark_count: 0,
                        recommended_mode: "doc-mrc".to_string(),
                        is_vector_source: false,
                        suggested_output,
                        relative_subpath: rel_str,
                        needs_password: true,
                        error: Some(IpcError::new(
                            "PASSWORD_REQUIRED",
                            "PDF requires a password",
                        )),
                    });
                }
                Err(e) => {
                    results.push(PdfInspectItem {
                        path: path_str,
                        file_name,
                        size_bytes,
                        page_count: 0,
                        bookmark_count: 0,
                        recommended_mode: "doc-mrc".to_string(),
                        is_vector_source: false,
                        suggested_output,
                        relative_subpath: rel_str,
                        needs_password: false,
                        error: Some(IpcError::from(e)),
                    });
                }
            }
        }
        Ok(results)
    })
    .await
    .map_err(|e| IpcError::new("TASK_PANIC", format!("inspect_pdfs panicked: {e}")))?
}

struct PreparedTask {
    task_id: String,
    in_path: PathBuf,
    out_path: PathBuf,
    mode_override: Option<ModeType>,
    password: Option<String>,
}

#[tauri::command]
pub fn start_batch_compress(
    app: AppHandle,
    state: State<'_, AppState>,
    req: BatchCompressRequest,
) -> Result<(), IpcError> {
    if req.tasks.is_empty() {
        return Err(IpcError::new("EMPTY_BATCH", "No PDF files queued"));
    }
    if state
        .running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(IpcError::new(
            "BUSY",
            "A compression batch is already running",
        ));
    }

    let out_dir = match req.output_dir.as_deref().map(str::trim) {
        Some(s) if !s.is_empty() => {
            let d = PathBuf::from(s);
            if !d.is_dir() {
                state.running.store(false, Ordering::SeqCst);
                return Err(IpcError::new(
                    "INVALID_DIR",
                    "Selected output directory does not exist",
                ));
            }
            Some(d)
        }
        _ => None,
    };

    let suffix = req.output_suffix.as_deref().unwrap_or("_minraster");
    let mut valid_inputs = Vec::new();
    let mut precheck_errors: Vec<(String, IpcError)> = Vec::new();
    let mut raw_validated: Vec<(usize, PathBuf)> = Vec::new();

    for (idx, t) in req.tasks.iter().enumerate() {
        match validate_pdf_input(&t.input_path) {
            Ok(p) => {
                valid_inputs.push(p.clone());
                raw_validated.push((idx, p));
            }
            Err(e) => {
                precheck_errors.push((t.id.clone(), e));
            }
        }
    }

    let mut prepared_jobs: Vec<PreparedTask> = Vec::with_capacity(raw_validated.len());
    for (idx, in_p) in raw_validated {
        let t = &req.tasks[idx];
        match resolve_and_validate_output_with_options(
            &in_p,
            t.output_path.as_deref(),
            out_dir.as_deref(),
            suffix,
            t.relative_subpath.as_deref(),
            req.preserve_dir_tree,
            &valid_inputs,
        ) {
            Ok(out_p) => prepared_jobs.push(PreparedTask {
                task_id: t.id.clone(),
                in_path: in_p,
                out_path: out_p,
                mode_override: t.mode_override,
                password: t.password.clone().filter(|s| !s.is_empty()),
            }),
            Err(e) => precheck_errors.push((t.id.clone(), e)),
        }
    }

    let base_cfg = CompressConfig {
        mode: req.mode,
        preset: req.preset,
        mask_codec: req.mask_codec,
        keep_bookmarks: req.keep_bookmarks,
        watermark: req.watermark.and_then(|s| {
            let tr = s.trim().to_string();
            if tr.is_empty() {
                None
            } else {
                Some(tr)
            }
        }),
        watermark_mode: req.watermark_mode,
        watermark_strength: req.watermark_strength,
        watermark_density: req.watermark_density,
        ..Default::default()
    };

    state.cancel_flag.store(false, Ordering::SeqCst);
    let cancel_flag = Arc::clone(&state.cancel_flag);
    let running_flag = Arc::clone(&state.running);

    std::thread::spawn(move || {
        use tauri::Manager as _;

        for (task_id, err) in precheck_errors {
            let _ = app.emit(
                "compression-progress",
                BatchEventPayload {
                    task_id,
                    kind: "error",
                    completed: 0,
                    total: 0,
                    route: None,
                    output_path: None,
                    output_bytes: None,
                    orig_bytes: None,
                    avg_kb_per_page: None,
                    is_vector_source: None,
                    font_objects_count: None,
                    extracted_text_chars: None,
                    bookmarks_preserved: None,
                    elapsed_sec: None,
                    error: Some(err),
                },
            );
        }

        for job in prepared_jobs {
            if cancel_flag.load(Ordering::Relaxed) {
                let _ = app.emit(
                    "compression-progress",
                    BatchEventPayload {
                        task_id: job.task_id,
                        kind: "cancelled",
                        completed: 0,
                        total: 0,
                        route: None,
                        output_path: None,
                        output_bytes: None,
                        orig_bytes: None,
                        avg_kb_per_page: None,
                        is_vector_source: None,
                        font_objects_count: None,
                        extracted_text_chars: None,
                        bookmarks_preserved: None,
                        elapsed_sec: None,
                        error: None,
                    },
                );
                continue;
            }

            let mut task_cfg = base_cfg.clone();
            if let Some(m) = job.mode_override {
                task_cfg.mode = m;
            }
            task_cfg.password = job.password.clone();

            let tid_prog = job.task_id.clone();
            let app_prog = app.clone();
            let res = compress_pdf(
                &job.in_path,
                &job.out_path,
                &task_cfg,
                None,
                Some(Arc::clone(&cancel_flag)),
                move |ev| {
                    let _ = app_prog.emit(
                        "compression-progress",
                        BatchEventPayload {
                            task_id: tid_prog.clone(),
                            kind: "progress",
                            completed: ev.completed,
                            total: ev.total,
                            route: Some(ev.route),
                            output_path: None,
                            output_bytes: None,
                            orig_bytes: None,
                            avg_kb_per_page: None,
                            is_vector_source: None,
                            font_objects_count: None,
                            extracted_text_chars: None,
                            bookmarks_preserved: None,
                            elapsed_sec: None,
                            error: None,
                        },
                    );
                },
            );

            match res {
                Ok(sum) => {
                    if let (Ok(oc), Ok(cc)) =
                        (job.in_path.canonicalize(), job.out_path.canonicalize())
                    {
                        let st = app.state::<AppState>();
                        if let Ok(mut guard) = st.allowed_compare_pairs.lock() {
                            guard.insert((oc.clone(), cc.clone()));
                        }
                        if let Ok(mut guard) = st.allowed_output_files.lock() {
                            guard.insert(cc);
                        }
                        if let Some(pwd) = &job.password {
                            if let Ok(mut pguard) = st.session_passwords.lock() {
                                pguard.insert(oc, pwd.clone());
                            }
                        }
                    }
                    let _ = app.emit(
                        "compression-progress",
                        BatchEventPayload {
                            task_id: job.task_id,
                            kind: "done",
                            completed: sum.pages_processed,
                            total: sum.pages_processed,
                            route: Some(sum.resolved_mode),
                            output_path: Some(sum.output_pdf),
                            output_bytes: Some(sum.output_bytes),
                            orig_bytes: Some(sum.orig_bytes),
                            avg_kb_per_page: Some(sum.avg_kb_per_page),
                            is_vector_source: Some(sum.is_vector_source),
                            font_objects_count: Some(sum.font_objects_count),
                            extracted_text_chars: Some(sum.extracted_text_chars),
                            bookmarks_preserved: Some(sum.bookmarks_preserved),
                            elapsed_sec: Some(sum.elapsed_sec),
                            error: None,
                        },
                    );
                }
                Err(CoreError::Cancelled) => {
                    // StreamingPdfWriter cleans up its .tmp on drop; never delete existing output files.
                    let _ = app.emit(
                        "compression-progress",
                        BatchEventPayload {
                            task_id: job.task_id,
                            kind: "cancelled",
                            completed: 0,
                            total: 0,
                            route: None,
                            output_path: None,
                            output_bytes: None,
                            orig_bytes: None,
                            avg_kb_per_page: None,
                            is_vector_source: None,
                            font_objects_count: None,
                            extracted_text_chars: None,
                            bookmarks_preserved: None,
                            elapsed_sec: None,
                            error: None,
                        },
                    );
                }
                Err(err) => {
                    let _ = app.emit(
                        "compression-progress",
                        BatchEventPayload {
                            task_id: job.task_id,
                            kind: "error",
                            completed: 0,
                            total: 0,
                            route: None,
                            output_path: None,
                            output_bytes: None,
                            orig_bytes: None,
                            avg_kb_per_page: None,
                            is_vector_source: None,
                            font_objects_count: None,
                            extracted_text_chars: None,
                            bookmarks_preserved: None,
                            elapsed_sec: None,
                            error: Some(IpcError::from(err)),
                        },
                    );
                }
            }
        }

        running_flag.store(false, Ordering::SeqCst);
        let _ = app.emit(
            "compression-progress",
            BatchEventPayload {
                task_id: String::new(),
                kind: "batch_finished",
                completed: 0,
                total: 0,
                route: None,
                output_path: None,
                output_bytes: None,
                orig_bytes: None,
                avg_kb_per_page: None,
                is_vector_source: None,
                font_objects_count: None,
                extracted_text_chars: None,
                bookmarks_preserved: None,
                elapsed_sec: None,
                error: None,
            },
        );
    });

    Ok(())
}

#[tauri::command]
pub fn cancel_compression(state: State<'_, AppState>) {
    state.cancel_flag.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn render_compare_pair(
    state: State<'_, AppState>,
    orig_path: String,
    comp_path: String,
    page_number: usize,
) -> Result<ComparePreviewResponse, IpcError> {
    let (o_canon, c_canon, pwd) = {
        let guard = state
            .allowed_compare_pairs
            .lock()
            .map_err(|_| IpcError::new("STATE_LOCK", "Failed to read session whitelist"))?;
        let (o, c) =
            check_compare_pair_allowed(&guard, Path::new(&orig_path), Path::new(&comp_path))?;
        let p = state
            .session_passwords
            .lock()
            .ok()
            .and_then(|m| m.get(&o).cloned());
        (o, c, p)
    };

    let pair = tauri::async_runtime::spawn_blocking(move || {
        render_compare_pair_with_password(&o_canon, &c_canon, page_number, 160, pwd.as_deref())
    })
    .await
    .map_err(|e| IpcError::new("TASK_PANIC", format!("render_compare_pair panicked: {e}")))?
    .map_err(IpcError::from)?;

    let b64 = base64::engine::general_purpose::STANDARD;
    let orig_data_url = format!("data:image/png;base64,{}", b64.encode(&pair.orig_png));
    let comp_data_url = format!("data:image/png;base64,{}", b64.encode(&pair.comp_png));

    Ok(ComparePreviewResponse {
        page_1based: pair.page_1based,
        total_pages: pair.total_pages,
        width: pair.width,
        height: pair.height,
        ssim2: pair.ssim2,
        font_objects_count: pair.font_objects_count,
        extracted_text_chars: pair.extracted_text_chars,
        bookmarks: pair.bookmarks,
        orig_data_url,
        comp_data_url,
    })
}

/// Binary IPC transport for 1:1 compare modal: `[u32 meta_len][meta_json][u32 orig_len][orig_png][comp_png]`.
#[tauri::command]
pub async fn render_compare_pair_bin(
    state: State<'_, AppState>,
    orig_path: String,
    comp_path: String,
    page_number: usize,
) -> Result<tauri::ipc::Response, IpcError> {
    let (o_canon, c_canon, pwd) = {
        let guard = state
            .allowed_compare_pairs
            .lock()
            .map_err(|_| IpcError::new("STATE_LOCK", "Failed to read session whitelist"))?;
        let (o, c) =
            check_compare_pair_allowed(&guard, Path::new(&orig_path), Path::new(&comp_path))?;
        let p = state
            .session_passwords
            .lock()
            .ok()
            .and_then(|m| m.get(&o).cloned());
        (o, c, p)
    };

    let pair = tauri::async_runtime::spawn_blocking(move || {
        render_compare_pair_with_password(&o_canon, &c_canon, page_number, 160, pwd.as_deref())
    })
    .await
    .map_err(|e| {
        IpcError::new(
            "TASK_PANIC",
            format!("render_compare_pair_bin panicked: {e}"),
        )
    })?
    .map_err(IpcError::from)?;

    let meta = CompareBinaryMeta {
        page_1based: pair.page_1based,
        total_pages: pair.total_pages,
        width: pair.width,
        height: pair.height,
        ssim2: pair.ssim2,
        font_objects_count: pair.font_objects_count,
        extracted_text_chars: pair.extracted_text_chars,
        bookmarks: pair.bookmarks,
    };
    let meta_bytes =
        serde_json::to_vec(&meta).map_err(|e| IpcError::new("SERIALIZE_ERR", e.to_string()))?;

    let mut frame =
        Vec::with_capacity(8 + meta_bytes.len() + pair.orig_png.len() + pair.comp_png.len());
    frame.extend_from_slice(&(meta_bytes.len() as u32).to_le_bytes());
    frame.extend_from_slice(&meta_bytes);
    frame.extend_from_slice(&(pair.orig_png.len() as u32).to_le_bytes());
    frame.extend_from_slice(&pair.orig_png);
    frame.extend_from_slice(&pair.comp_png);

    Ok(tauri::ipc::Response::new(frame))
}

#[tauri::command]
pub fn open_output_file(state: State<'_, AppState>, path: String) -> Result<(), IpcError> {
    let canon = validate_pdf_input(&path)?;
    {
        let guard = state
            .allowed_output_files
            .lock()
            .map_err(|_| IpcError::new("STATE_LOCK", "Failed to read output whitelist"))?;
        if !guard.contains(&canon) {
            return Err(IpcError::new(
                "UNAUTHORIZED_OPEN_PATH",
                "Opening files is restricted to completed session outputs",
            ));
        }
    }
    tauri_plugin_opener::open_path(canon.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|e| IpcError::new("OPEN_FAILED", e.to_string()))
}

#[tauri::command]
pub fn save_report_file(path: String, content: String) -> Result<(), IpcError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(IpcError::new("INVALID_PATH", "Empty report path"));
    }
    if content.len() > 10 * 1024 * 1024 {
        return Err(IpcError::new("TOO_LARGE", "Report exceeds 10 MB limit"));
    }
    let p = PathBuf::from(trimmed);
    let valid_ext = p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("csv") || s.eq_ignore_ascii_case("json"))
        .unwrap_or(false);
    if !valid_ext {
        return Err(IpcError::new(
            "INVALID_PATH",
            "Only .csv or .json report files are supported",
        ));
    }
    std::fs::write(&p, content).map_err(|e| IpcError::new("IO_ERROR", e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ipc_security_path_validation() {
        let dir = tempfile::tempdir().unwrap();
        let valid_pdf = dir.path().join("sample.pdf");
        let txt_file = dir.path().join("notes.txt");
        std::fs::write(&valid_pdf, b"%PDF-1.5\n").unwrap();
        std::fs::write(&txt_file, b"hello").unwrap();

        // 1. Valid PDF passes
        let canon = validate_pdf_input(valid_pdf.to_str().unwrap()).unwrap();
        assert!(canon.is_file());

        // 2. Non-PDF rejected
        let err = validate_pdf_input(txt_file.to_str().unwrap()).unwrap_err();
        assert_eq!(err.code, "INVALID_PATH");

        // 3. Missing file rejected
        let err2 =
            validate_pdf_input(dir.path().join("missing.pdf").to_str().unwrap()).unwrap_err();
        assert_eq!(err2.code, "INVALID_PATH");

        // 4. Attempting to overwrite source PDF rejected with UNSAFE_OUTPUT_PATH
        let inputs = vec![canon.clone()];
        let err3 =
            resolve_and_validate_output(&canon, Some(canon.to_str().unwrap()), None, &inputs)
                .unwrap_err();
        assert_eq!(err3.code, "UNSAFE_OUTPUT_PATH");

        // 5. Default safe output passes
        let safe_out = resolve_and_validate_output(&canon, None, None, &inputs).unwrap();
        assert_ne!(safe_out, canon);
        assert!(safe_out.to_string_lossy().ends_with("_minraster.pdf"));

        // 6. Unauthorized compare pair rejected
        let out_dummy = dir.path().join("out.pdf");
        std::fs::write(&out_dummy, b"%PDF-1.5\n").unwrap();
        let empty = HashSet::new();
        let err4 = check_compare_pair_allowed(&empty, &valid_pdf, &out_dummy).unwrap_err();
        assert_eq!(err4.code, "UNAUTHORIZED_COMPARE_PATH");
    }

    #[test]
    fn test_collect_pdf_inputs_filters_and_expands_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("sub");
        let hidden = dir.path().join(".hidden");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&hidden).unwrap();

        let p1 = dir.path().join("a.pdf");
        let p2 = nested.join("b.PDF");
        let p_hidden = hidden.join("secret.pdf");
        let p_txt = dir.path().join("ignore.txt");
        std::fs::write(&p1, b"%PDF-1.5\n").unwrap();
        std::fs::write(&p2, b"%PDF-1.5\n").unwrap();
        std::fs::write(&p_hidden, b"%PDF-1.5\n").unwrap();
        std::fs::write(&p_txt, b"text").unwrap();

        let found = collect_pdf_inputs(&[
            dir.path().to_str().unwrap().to_string(),
            p1.to_str().unwrap().to_string(),
            p_txt.to_str().unwrap().to_string(),
        ])
        .unwrap();
        assert_eq!(found.len(), 2);
        assert!(found.contains(&p1.canonicalize().unwrap()));
        assert!(found.contains(&p2.canonicalize().unwrap()));

        let with_rel =
            collect_pdf_inputs_with_rel(&[dir.path().to_str().unwrap().to_string()]).unwrap();
        assert!(with_rel
            .iter()
            .any(|(_, rel)| rel.as_deref() == Some(Path::new("sub/b.PDF"))));

        // Verify preserve_dir_tree and custom suffix sanitization
        let out_dir = tempfile::tempdir().unwrap();
        let nested_out = resolve_and_validate_output_with_options(
            &p2.canonicalize().unwrap(),
            None,
            Some(out_dir.path()),
            "_protected",
            Some("../../sub/b.PDF"),
            true,
            &found,
        )
        .unwrap();
        assert!(nested_out.ends_with("sub/b_protected.pdf"));

        let empty_err = collect_pdf_inputs(&[p_txt.to_str().unwrap().to_string()]).unwrap_err();
        assert_eq!(empty_err.code, "INVALID_PATH");
    }
}
