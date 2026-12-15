//! Lightweight release metrics for README / website highlights.
//!
//! Measures open / slice / heatmap render wall times and peak process RSS
//! for the sample demo NetCDF (CPU path, no GUI).

use std::path::PathBuf;
use std::time::Instant;

use app_core::AppSession;
use plot_core::PlotKind;
use plot_heatmap::HeatmapPlot;
use plot_line::LinePlot;

fn rss_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb);
        }
    }
    None
}

fn fmt_ms(ms: f64) -> String {
    if ms < 10.0 {
        format!("{ms:.2} ms")
    } else {
        format!("{ms:.1} ms")
    }
}

fn fmt_mb(kb: u64) -> String {
    format!("{:.1} MB", kb as f64 / 1024.0)
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("tests/data/wrfout_demo.nc"));

    let mut peak_rss = rss_kb().unwrap_or(0);
    let bump = |peak: &mut u64| {
        if let Some(kb) = rss_kb() {
            *peak = (*peak).max(kb);
        }
    };

    let warm_start = Instant::now();
    let mut session = AppSession::new();
    let cold_init_ms = warm_start.elapsed().as_secs_f64() * 1000.0;
    bump(&mut peak_rss);

    let t0 = Instant::now();
    let id = session.open_path_with_recent(&path, false)?;
    let open_ms = t0.elapsed().as_secs_f64() * 1000.0;
    bump(&mut peak_rss);

    let ds = session
        .dataset(id)
        .ok_or_else(|| anyhow::anyhow!("dataset missing after open"))?;
    let var = ds
        .variables()
        .into_iter()
        .find(|v| v.name == "T2")
        .or_else(|| ds.variables().into_iter().find(|v| v.shape.len() >= 2))
        .map(|v| v.name.clone())
        .ok_or_else(|| anyhow::anyhow!("no plottable variable"))?;
    let n_vars = ds.variables().len();
    let name = ds.name.clone();

    let t1 = Instant::now();
    let idx = session.create_plot_for_variable(id, &var, PlotKind::Heatmap)?;
    let create_ms = t1.elapsed().as_secs_f64() * 1000.0;
    bump(&mut peak_rss);

    let plot = session
        .plots()
        .get(idx)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("plot missing"))?;
    let t2 = Instant::now();
    let array = session.load_plot_array(&plot)?;
    let slice_ms = t2.elapsed().as_secs_f64() * 1000.0;
    bump(&mut peak_rss);

    let cells = array.values.len();
    let shape = array.shape.clone();

    let t3 = Instant::now();
    let _img = HeatmapPlot::render(&plot, &array, 960, 640);
    let heatmap_ms = t3.elapsed().as_secs_f64() * 1000.0;
    bump(&mut peak_rss);

    // Also time a 1-D line render when possible (reuse PSFC / first 1-D-capable var).
    let line_ms = {
        let line_var = session
            .dataset(id)
            .and_then(|d| {
                d.variables()
                    .into_iter()
                    .find(|v| v.name == "PSFC" || v.shape.len() == 1)
                    .map(|v| v.name.clone())
            })
            .unwrap_or(var.clone());
        let line_idx = session.create_plot_for_variable(id, &line_var, PlotKind::Line)?;
        let line_plot = session.plots().get(line_idx).cloned().unwrap();
        session.set_active_plot(line_idx);
        let line_array = session.load_plot_array(&line_plot)?;
        let t = Instant::now();
        let _ = LinePlot::render(&line_plot, &line_array, 960, 640);
        Some(t.elapsed().as_secs_f64() * 1000.0)
    };
    bump(&mut peak_rss);

    // Binary size of the release desktop app when present.
    let bin = PathBuf::from("target/release/scidata-studio");
    let bin_mb = std::fs::metadata(&bin)
        .ok()
        .map(|m| m.len() as f64 / (1024.0 * 1024.0));

    println!("# SciData Studio metrics");
    println!("file={}", path.display());
    println!("dataset={name}");
    println!("variables={n_vars}");
    println!("plot_variable={var}");
    println!("slice_shape={shape:?}");
    println!("slice_cells={cells}");
    println!("session_init_ms={cold_init_ms:.3}");
    println!("open_ms={open_ms:.3}");
    println!("create_heatmap_ms={create_ms:.3}");
    println!("read_slice_ms={slice_ms:.3}");
    println!("render_heatmap_960x640_ms={heatmap_ms:.3}");
    if let Some(ms) = line_ms {
        println!("render_line_960x640_ms={ms:.3}");
    }
    println!("peak_rss_kb={peak_rss}");
    println!("peak_rss_mb={:.2}", peak_rss as f64 / 1024.0);
    if let Some(mb) = bin_mb {
        println!("release_binary_mb={mb:.2}");
    }
    // Human summary block for docs.
    println!();
    println!("## summary");
    println!(
        "- Open sample NetCDF: **{}**",
        fmt_ms(open_ms)
    );
    println!(
        "- Heatmap render 960×640: **{}**",
        fmt_ms(heatmap_ms)
    );
    if let Some(ms) = line_ms {
        println!("- Line render 960×640: **{}**", fmt_ms(ms));
    }
    println!("- Peak RSS (headless bench): **{}**", fmt_mb(peak_rss));
    if let Some(mb) = bin_mb {
        println!("- Release binary: **{mb:.1} MB**");
    }

    Ok(())
}
