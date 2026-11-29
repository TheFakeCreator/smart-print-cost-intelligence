use std::path::Path;

use image::RgbImage;
use pdfium_render::prelude::*;
use thiserror::Error;

use crate::models::{JobAnalysis, PageCoverage};

#[derive(Debug, Error)]
pub enum AnalysisError {
    #[error("PDFium library not found or failed to initialize: {0}")]
    PdfiumInit(String),
    #[error("Failed to load PDF document: {0}")]
    PdfLoad(String),
    #[error("Failed to render page {0}: {1}")]
    PageRender(u32, String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

/// Computes CMYK ink coverage fractions and colour classification from an RGB bitmap.
/// Uses standard RGB -> CMYK conversion with simple Under-Color Removal (UCR).
pub fn analyze_rgb_page(page_number: u32, width_mm: f64, height_mm: f64, img: &RgbImage) -> PageCoverage {
    let total_pixels = (img.width() as u64 * img.height() as u64).max(1) as f64;
    let mut sum_c = 0.0;
    let mut sum_m = 0.0;
    let mut sum_y = 0.0;
    let mut sum_k = 0.0;
    let mut color_pixels = 0u64;

    for pixel in img.pixels() {
        let r = pixel[0] as f64 / 255.0;
        let g = pixel[1] as f64 / 255.0;
        let b = pixel[2] as f64 / 255.0;

        // Detect non-grayscale pixels (tolerance 3/255 for anti-aliasing noise)
        let max_rgb = r.max(g).max(b);
        let min_rgb = r.min(g).min(b);
        if (max_rgb - min_rgb) > 0.015 {
            color_pixels += 1;
        }

        let k = 1.0 - max_rgb;
        if k < 0.999 {
            let denom = 1.0 - k;
            sum_c += (1.0 - r - k) / denom;
            sum_m += (1.0 - g - k) / denom;
            sum_y += (1.0 - b - k) / denom;
        }
        sum_k += k;
    }

    let is_color = (color_pixels as f64 / total_pixels) > 0.001; // >0.1% chromatic pixels

    PageCoverage {
        page_number,
        width_mm,
        height_mm,
        is_color,
        cyan: sum_c / total_pixels,
        magenta: sum_m / total_pixels,
        yellow: sum_y / total_pixels,
        black: sum_k / total_pixels,
    }
}

/// Analyses a PDF file using PDFium and optionally writes PNG preview thumbnails into `preview_dir`.
pub fn bind_pdfium() -> Result<Pdfium, String> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let bindings = exe_dir
        .and_then(|dir| Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&dir)).ok())
        .or_else(|| Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./")).ok())
        .or_else(|| Pdfium::bind_to_system_library().ok())
        .ok_or_else(|| "Could not load pdfium library from exe directory, cwd, or system path".to_string())?;
    Ok(Pdfium::new(bindings))
}

pub fn analyze_pdf_file(
    pdf_path: &Path,
    preview_dir: Option<&Path>,
    dpi: u16,
) -> Result<JobAnalysis, AnalysisError> {
    let pdfium = bind_pdfium().map_err(AnalysisError::PdfiumInit)?;
    let doc = pdfium
        .load_pdf_from_file(pdf_path, None)
        .map_err(|e| AnalysisError::PdfLoad(e.to_string()))?;

    if let Some(dir) = preview_dir {
        std::fs::create_dir_all(dir)?;
    }

    let mut pages = Vec::with_capacity(doc.pages().len() as usize);
    let mut color_pages = 0u32;
    let mut bw_pages = 0u32;

    for (idx, page) in doc.pages().iter().enumerate() {
        let page_num = (idx + 1) as u32;
        // 1 PDF point = 25.4 / 72 mm
        let width_mm = (page.width().value as f64) * 25.4 / 72.0;
        let height_mm = (page.height().value as f64) * 25.4 / 72.0;

        let target_width_px = ((width_mm / 25.4) * dpi as f64).round().max(100.0) as i32;
        let render_cfg = PdfRenderConfig::new().set_target_width(target_width_px);
        let bitmap = page
            .render_with_config(&render_cfg)
            .map_err(|e| AnalysisError::PageRender(page_num, e.to_string()))?;

        let dyn_img = bitmap.as_image();
        let rgb = dyn_img.to_rgb8();

        if let Some(dir) = preview_dir {
            let out_png = dir.join(format!("page_{page_num:03}.png"));
            rgb.save(&out_png)
                .map_err(|e| AnalysisError::PageRender(page_num, e.to_string()))?;
        }

        let cov = analyze_rgb_page(page_num, width_mm, height_mm, &rgb);
        if cov.is_color {
            color_pages += 1;
        } else {
            bw_pages += 1;
        }
        pages.push(cov);
    }

    Ok(JobAnalysis {
        page_count: pages.len() as u32,
        color_pages,
        bw_pages,
        pages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn pure_white_page_has_zero_coverage_and_is_bw() {
        let img = RgbImage::from_pixel(10, 10, Rgb([255, 255, 255]));
        let cov = analyze_rgb_page(1, 210.0, 297.0, &img);
        assert!(!cov.is_color);
        assert!(cov.black < 1e-6);
        assert!(cov.cyan < 1e-6);
    }

    #[test]
    fn pure_red_page_is_color_with_magenta_and_yellow() {
        let img = RgbImage::from_pixel(10, 10, Rgb([255, 0, 0]));
        let cov = analyze_rgb_page(1, 210.0, 297.0, &img);
        assert!(cov.is_color);
        assert!((cov.magenta - 1.0).abs() < 1e-6);
        assert!((cov.yellow - 1.0).abs() < 1e-6);
        assert!(cov.cyan < 1e-6);
    }
}
