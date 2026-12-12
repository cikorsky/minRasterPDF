use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use minrasterpdf_core::{
    compress_pdf, find_pdfium_library, rasterize_pdf, verify_compressed_pdf_with_password,
    CompressConfig, MaskCodecType, ModeType, PresetType, WatermarkDensity, WatermarkMode,
    WatermarkStrength,
};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliMode {
    Auto,
    DocMrc,
    PptAdaptive,
}

impl From<CliMode> for ModeType {
    fn from(m: CliMode) -> Self {
        match m {
            CliMode::Auto => ModeType::Auto,
            CliMode::DocMrc => ModeType::DocMrc,
            CliMode::PptAdaptive => ModeType::PptAdaptive,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliPreset {
    Screen,
    Balanced,
    Print,
}

impl From<CliPreset> for PresetType {
    fn from(p: CliPreset) -> Self {
        match p {
            CliPreset::Screen => PresetType::Screen,
            CliPreset::Balanced => PresetType::Balanced,
            CliPreset::Print => PresetType::Print,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliMaskCodec {
    Auto,
    Ccitt4,
    Flate,
    Jbig2,
}

impl From<CliMaskCodec> for MaskCodecType {
    fn from(c: CliMaskCodec) -> Self {
        match c {
            CliMaskCodec::Auto => MaskCodecType::Auto,
            CliMaskCodec::Ccitt4 => MaskCodecType::Ccitt4,
            CliMaskCodec::Flate => MaskCodecType::Flate,
            CliMaskCodec::Jbig2 => MaskCodecType::Jbig2,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliWmMode {
    Overlay,
    BurnIn,
}

impl From<CliWmMode> for WatermarkMode {
    fn from(v: CliWmMode) -> Self {
        match v {
            CliWmMode::Overlay => WatermarkMode::Overlay,
            CliWmMode::BurnIn => WatermarkMode::BurnIn,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliWmStrength {
    Light,
    Medium,
    Strong,
}

impl From<CliWmStrength> for WatermarkStrength {
    fn from(v: CliWmStrength) -> Self {
        match v {
            CliWmStrength::Light => WatermarkStrength::Light,
            CliWmStrength::Medium => WatermarkStrength::Medium,
            CliWmStrength::Strong => WatermarkStrength::Strong,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliWmDensity {
    Sparse,
    Normal,
    Dense,
}

impl From<CliWmDensity> for WatermarkDensity {
    fn from(v: CliWmDensity) -> Self {
        match v {
            CliWmDensity::Sparse => WatermarkDensity::Sparse,
            CliWmDensity::Normal => WatermarkDensity::Normal,
            CliWmDensity::Dense => WatermarkDensity::Dense,
        }
    }
}

#[derive(Parser)]
#[command(
    name = "minrasterpdf",
    version,
    about = "Cross-platform Pure Rust PDF rasterization and anti-copy compression tool"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Compress a PDF into an anti-copy raster PDF via MRC or Perceptual Adaptive route
    Compress {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, value_enum, default_value_t = CliMode::Auto)]
        mode: CliMode,
        #[arg(long, value_enum, default_value_t = CliPreset::Balanced)]
        preset: CliPreset,
        #[arg(long, value_enum, default_value_t = CliMaskCodec::Auto)]
        mask_codec: CliMaskCodec,
        #[arg(long)]
        workers: Option<usize>,
        #[arg(long)]
        save_raster: Option<PathBuf>,
        #[arg(long, default_value_t = 200)]
        raster_dpi: u32,
        #[arg(long)]
        watermark: Option<String>,
        #[arg(long, value_enum, default_value_t = CliWmMode::Overlay)]
        watermark_mode: CliWmMode,
        #[arg(long, value_enum, default_value_t = CliWmStrength::Light)]
        watermark_strength: CliWmStrength,
        #[arg(long, value_enum, default_value_t = CliWmDensity::Normal)]
        watermark_density: CliWmDensity,
        #[arg(long)]
        password: Option<String>,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long)]
        drop_bookmarks: bool,
        #[arg(long)]
        json: bool,
    },
    /// Convert a native PDF into a standard high-resolution image-only PDF
    Rasterize {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value_t = 200)]
        dpi: u32,
        #[arg(long, default_value_t = 90)]
        quality: u8,
        #[arg(long)]
        watermark: Option<String>,
        #[arg(long)]
        drop_bookmarks: bool,
    },
    /// Recursively batch-compress all PDFs in a directory
    Batch {
        input_dir: PathBuf,
        #[arg(short, long)]
        output_dir: PathBuf,
        #[arg(long, value_enum, default_value_t = CliMode::Auto)]
        mode: CliMode,
        #[arg(long, value_enum, default_value_t = CliPreset::Balanced)]
        preset: CliPreset,
        #[arg(long, value_enum, default_value_t = CliMaskCodec::Auto)]
        mask_codec: CliMaskCodec,
        #[arg(long)]
        workers: Option<usize>,
        #[arg(long)]
        watermark: Option<String>,
        #[arg(long, value_enum, default_value_t = CliWmMode::Overlay)]
        watermark_mode: CliWmMode,
        #[arg(long, value_enum, default_value_t = CliWmStrength::Light)]
        watermark_strength: CliWmStrength,
        #[arg(long, value_enum, default_value_t = CliWmDensity::Normal)]
        watermark_density: CliWmDensity,
        #[arg(long)]
        password: Option<String>,
        /// Optional path to write a CSV or JSON quality report (.csv or .json)
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Verify anti-copy protection, bookmarks, and SSIMULACRA2 perceptual quality
    Verify {
        orig: PathBuf,
        compressed: PathBuf,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long, default_value_t = 180)]
        dpi: u32,
        #[arg(long)]
        password: Option<String>,
        #[arg(long)]
        report_csv: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Check runtime dependencies (libpdfium, encoders, CPU threads)
    Doctor,
}

fn fmt_mib(bytes: u64) -> String {
    format!("{:.2} MiB", bytes as f64 / (1024.0 * 1024.0))
}

fn parse_1based_pages(spec: &str) -> Vec<usize> {
    spec.split(',')
        .filter_map(|s| s.trim().parse::<usize>().ok())
        .filter(|&n| n >= 1)
        .map(|n| n - 1)
        .collect()
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn collect_pdfs(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            collect_pdfs(&p, out)?;
        } else if p
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false)
        {
            out.push(p);
        }
    }
    Ok(())
}

fn run() -> Result<i32, Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Compress {
            input,
            output,
            mode,
            preset,
            mask_codec,
            workers,
            save_raster,
            raster_dpi,
            watermark,
            watermark_mode,
            watermark_strength,
            watermark_density,
            password,
            pages,
            drop_bookmarks,
            json,
        } => {
            let mut cfg = CompressConfig {
                mode: mode.into(),
                preset: preset.into(),
                mask_codec: mask_codec.into(),
                save_raster,
                raster_dpi,
                watermark,
                watermark_mode: watermark_mode.into(),
                watermark_strength: watermark_strength.into(),
                watermark_density: watermark_density.into(),
                keep_bookmarks: !drop_bookmarks,
                password,
                ..Default::default()
            };
            if let Some(w) = workers {
                cfg.workers = w.max(1);
            }

            let page_idx = pages.as_deref().map(parse_1based_pages);
            let sum = compress_pdf(&input, &output, &cfg, page_idx.as_deref(), None, |ev| {
                if !json
                    && (ev.completed <= 5 || ev.completed % 25 == 0 || ev.completed == ev.total)
                {
                    println!(
                        "  [{}/{}] p{}: {} ({:.1} KB)",
                        ev.completed,
                        ev.total,
                        ev.page_number,
                        ev.route,
                        ev.page_bytes as f64 / 1024.0
                    );
                }
            })?;

            if json {
                println!("{}", serde_json::to_string_pretty(&sum)?);
            } else {
                println!("\n=== minRasterPDF Summary ===");
                println!("Mode / Preset   : {} / {}", sum.resolved_mode, sum.preset);
                println!("Pages Processed : {}", sum.pages_processed);
                println!("Original Size   : {}", fmt_mib(sum.orig_bytes));
                if let Some(rb) = sum.raster_bytes {
                    let drop = (1.0 - sum.output_bytes as f64 / rb.max(1) as f64) * 100.0;
                    println!("Rasterized Size : {}", fmt_mib(rb));
                    println!(
                        "Compressed Size : {} (vs Raster: -{drop:.1}%)",
                        fmt_mib(sum.output_bytes)
                    );
                } else {
                    println!(
                        "Compressed Size : {} ({:.1} KB/page)",
                        fmt_mib(sum.output_bytes),
                        sum.avg_kb_per_page
                    );
                }
                println!(
                    "Anti-Copy Check : font_objects={} | extracted_text_chars={}",
                    sum.font_objects_count, sum.extracted_text_chars
                );
                println!("Bookmarks Kept  : {}", sum.bookmarks_preserved);
                println!("Routes          : {:?}", sum.route_counts);
                println!("Elapsed Time    : {:.2}s", sum.elapsed_sec);
            }
            Ok(0)
        }
        Commands::Rasterize {
            input,
            output,
            dpi,
            quality,
            watermark,
            drop_bookmarks,
        } => {
            let (pages, bytes) = rasterize_pdf(
                &input,
                &output,
                dpi,
                quality,
                watermark.as_deref(),
                !drop_bookmarks,
            )?;
            println!(
                "Rasterized {pages} pages at {dpi} DPI -> {} ({})",
                output.display(),
                fmt_mib(bytes)
            );
            Ok(0)
        }
        Commands::Batch {
            input_dir,
            output_dir,
            mode,
            preset,
            mask_codec,
            workers,
            watermark,
            watermark_mode,
            watermark_strength,
            watermark_density,
            password,
            report,
        } => {
            let mut pdfs = Vec::new();
            collect_pdfs(&input_dir, &mut pdfs)?;
            if pdfs.is_empty() {
                eprintln!("No PDF files found in {}", input_dir.display());
                return Ok(1);
            }
            std::fs::create_dir_all(&output_dir)?;
            let mut cfg = CompressConfig {
                mode: mode.into(),
                preset: preset.into(),
                mask_codec: mask_codec.into(),
                watermark,
                watermark_mode: watermark_mode.into(),
                watermark_strength: watermark_strength.into(),
                watermark_density: watermark_density.into(),
                password,
                ..Default::default()
            };
            if let Some(w) = workers {
                cfg.workers = w.max(1);
            }

            let mut summaries = Vec::with_capacity(pdfs.len());
            for (i, src) in pdfs.iter().enumerate() {
                let rel = src.strip_prefix(&input_dir).unwrap_or(src);
                let dst = output_dir.join(rel);
                println!("[{}/{}] {} ...", i + 1, pdfs.len(), rel.display());
                let sum = compress_pdf(src, &dst, &cfg, None, None, |_| {})?;
                println!(
                    "  Done: {} -> {} ({}, {:.2}s)",
                    fmt_mib(sum.orig_bytes),
                    fmt_mib(sum.output_bytes),
                    sum.resolved_mode,
                    sum.elapsed_sec
                );
                summaries.push(sum);
            }

            if let Some(rep_path) = report {
                if let Some(p) = rep_path.parent() {
                    if !p.as_os_str().is_empty() {
                        std::fs::create_dir_all(p)?;
                    }
                }
                let is_json = rep_path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case("json"))
                    .unwrap_or(false);
                if is_json {
                    std::fs::write(&rep_path, serde_json::to_string_pretty(&summaries)?)?;
                } else {
                    let mut f = File::create(&rep_path)?;
                    writeln!(
                        f,
                        "input_pdf,output_pdf,mode,preset,pages,orig_bytes,output_bytes,avg_kb_per_page,font_objects,extracted_text_chars,bookmarks_preserved,elapsed_sec"
                    )?;
                    for s in &summaries {
                        writeln!(
                            f,
                            "{},{},{},{},{},{},{},{:.2},{},{},{},{:.2}",
                            csv_escape(&s.input_pdf),
                            csv_escape(&s.output_pdf),
                            csv_escape(&s.resolved_mode),
                            csv_escape(&s.preset),
                            s.pages_processed,
                            s.orig_bytes,
                            s.output_bytes,
                            s.avg_kb_per_page,
                            s.font_objects_count,
                            s.extracted_text_chars,
                            s.bookmarks_preserved,
                            s.elapsed_sec
                        )?;
                    }
                }
                println!("Report saved -> {}", rep_path.display());
            }
            Ok(0)
        }
        Commands::Verify {
            orig,
            compressed,
            pages,
            dpi,
            password,
            report_csv,
            json,
        } => {
            let p_list: Option<Vec<usize>> = pages.as_deref().map(|s| {
                s.split(',')
                    .filter_map(|x| x.trim().parse::<usize>().ok())
                    .filter(|&n| n >= 1)
                    .collect()
            });
            let rep = verify_compressed_pdf_with_password(
                &orig,
                &compressed,
                p_list.as_deref(),
                dpi,
                password.as_deref(),
            )?;

            if let Some(csv_p) = report_csv {
                let mut f = File::create(&csv_p)?;
                writeln!(f, "page,ssim2,font_objects_count,extracted_text_chars")?;
                for pr in &rep.page_results {
                    writeln!(
                        f,
                        "{},{:.4},{},{}",
                        pr.page_1based, pr.ssim2, rep.font_objects_count, rep.extracted_text_chars
                    )?;
                }
            }

            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!("=== Verification Report ===");
                println!(
                    "Original        : {} | {} pages | {} bookmarks",
                    fmt_mib(rep.orig_bytes),
                    rep.orig_pages,
                    rep.orig_bookmarks
                );
                println!(
                    "Compressed      : {} | {} pages | {} bookmarks",
                    fmt_mib(rep.comp_bytes),
                    rep.comp_pages,
                    rep.comp_bookmarks
                );
                println!(
                    "Anti-Copy Check : font_objects={} | extracted_text_chars={}",
                    rep.font_objects_count, rep.extracted_text_chars
                );
                for pr in &rep.page_results {
                    println!(
                        "  Page {:4} -> SSIMULACRA2 = {:6.2}",
                        pr.page_1based, pr.ssim2
                    );
                }
            }
            Ok(
                if rep.font_objects_count == 0 && rep.extracted_text_chars == 0 {
                    0
                } else {
                    2
                },
            )
        }
        Commands::Doctor => {
            let lib = find_pdfium_library();
            let threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1);
            let jbig2 = minrasterpdf_core::encoders::find_jbig2_bin();
            println!("minRasterPDF Doctor");
            println!("-------------------");
            println!(
                "PDFium Library : {}",
                lib.map(|p| p.display().to_string())
                    .unwrap_or_else(|| "MISSING (run scripts/fetch-pdfium.sh)".to_string())
            );
            println!("JPEG Encoder   : Built-in MozJPEG (pure C/Rust, zero external CLI)");
            println!("SSIMULACRA2    : Built-in Rust ssimulacra2 v0.5 (in-memory)");
            println!("1-bit Mask     : Built-in CCITT Group 4 (fax) + Flate");
            println!(
                "JBIG2 Optional : {}",
                jbig2.unwrap_or_else(|| "Not installed (optional)".to_string())
            );
            println!("CPU Threads    : {threads}");
            Ok(0)
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::from(1)
        }
    }
}
