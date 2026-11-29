use std::path::Path;

use spci_core::{DispatchOptions, DispatchReceipt, PrintDispatcher, RepositoryError};

pub struct WindowsGdiDispatcher {
    pub max_dpi: i32,
}

impl Default for WindowsGdiDispatcher {
    fn default() -> Self {
        Self { max_dpi: 300 }
    }
}

impl PrintDispatcher for WindowsGdiDispatcher {
    fn dispatch_pdf(
        &self,
        printer_name: &str,
        pdf_path: &Path,
        options: &DispatchOptions,
    ) -> Result<DispatchReceipt, RepositoryError> {
        #[cfg(windows)]
        {
            dispatch_pdf_gdi_win(printer_name, pdf_path, options, self.max_dpi)
                .map_err(|e| RepositoryError::Storage(e.to_string()))
        }
        #[cfg(not(windows))]
        {
            let _ = (printer_name, pdf_path, options);
            Err(RepositoryError::Storage(
                "WindowsGdiDispatcher requires Windows".into(),
            ))
        }
    }
}

#[cfg(windows)]
fn dispatch_pdf_gdi_win(
    printer_name: &str,
    pdf_path: &Path,
    options: &DispatchOptions,
    max_dpi: i32,
) -> Result<DispatchReceipt, crate::WinPrintError> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use pdfium_render::prelude::*;
    use windows::Win32::Graphics::Gdi::{
        CreateDCW, DeleteDC, GetDeviceCaps, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DEVMODEW, DIB_RGB_COLORS, DMCOLOR_COLOR, DMCOLOR_MONOCHROME, DMDUP_SIMPLEX,
        DMDUP_VERTICAL, DM_COLOR, DM_COPIES, DM_DUPLEX, HDC, HORZRES, LOGPIXELSX, SRCCOPY,
        VERTRES,
    };
    use windows::Win32::Graphics::Printing::{
        ClosePrinter, DocumentPropertiesW, OpenPrinterW, PRINTER_HANDLE,
    };
    use windows::Win32::Storage::Xps::{DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
    const DM_OUT_BUFFER: u32 = 2;
    const DM_IN_BUFFER: u32 = 8;
    use windows::core::{PCWSTR, PWSTR};

    use crate::WinPrintError;

    struct PrinterGuard(PRINTER_HANDLE);
    impl Drop for PrinterGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = ClosePrinter(self.0);
            }
        }
    }

    struct DcGuard(HDC);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    let mut wide_printer = to_wide(printer_name);
    let mut handle = PRINTER_HANDLE::default();
    unsafe {
        OpenPrinterW(PCWSTR(wide_printer.as_ptr()), &mut handle, None)
            .map_err(|e| WinPrintError::Api(format!("OpenPrinterW failed: {e}")))?;
    }
    let _printer_guard = PrinterGuard(handle);

    // Query required DEVMODEW size
    let dm_size = unsafe {
        DocumentPropertiesW(
            None,
            handle,
            PWSTR(wide_printer.as_mut_ptr()),
            None,
            None,
            0,
        )
    };
    if dm_size <= 0 {
        return Err(WinPrintError::Api("DocumentPropertiesW size query failed".into()));
    }

    let mut dm_buf = vec![0u8; dm_size as usize];
    let dm_ptr = dm_buf.as_mut_ptr() as *mut DEVMODEW;

    let res = unsafe {
        DocumentPropertiesW(
            None,
            handle,
            PWSTR(wide_printer.as_mut_ptr()),
            Some(dm_ptr),
            None,
            DM_OUT_BUFFER,
        )
    };
    if res < 0 {
        return Err(WinPrintError::Api("DocumentPropertiesW read failed".into()));
    }

    // Apply requested JobTicket settings into DEVMODEW
    unsafe {
        let dm = &mut *dm_ptr;
        dm.dmFields |= DM_COPIES | DM_DUPLEX | DM_COLOR;
        dm.Anonymous1.Anonymous1.dmCopies = options.copies.clamp(1, i16::MAX as u32) as i16;
        dm.dmDuplex = if options.duplex {
            DMDUP_VERTICAL
        } else {
            DMDUP_SIMPLEX
        };
        dm.dmColor = if options.color {
            DMCOLOR_COLOR
        } else {
            DMCOLOR_MONOCHROME
        };

        let _ = DocumentPropertiesW(
            None,
            handle,
            PWSTR(wide_printer.as_mut_ptr()),
            Some(dm_ptr),
            Some(dm_ptr),
            DM_IN_BUFFER | DM_OUT_BUFFER,
        );
    }

    let driver_wide = to_wide("WINSPOOL");
    let hdc = unsafe {
        CreateDCW(
            PCWSTR(driver_wide.as_ptr()),
            PCWSTR(wide_printer.as_ptr()),
            PCWSTR::null(),
            Some(dm_ptr),
        )
    };
    if hdc.is_invalid() {
        return Err(WinPrintError::Api("CreateDCW failed for printer".into()));
    }
    let _dc_guard = DcGuard(hdc);

    let (horz_res, vert_res, dpi_x) = unsafe {
        (
            GetDeviceCaps(Some(hdc), HORZRES),
            GetDeviceCaps(Some(hdc), VERTRES),
            GetDeviceCaps(Some(hdc), LOGPIXELSX).clamp(72, max_dpi),
        )
    };

    // Initialize PDFium
    let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./"))
        .or_else(|_| Pdfium::bind_to_system_library())
        .map_err(|e| WinPrintError::Api(format!("PDFium init failed: {e}")))?;
    let pdfium = Pdfium::new(bindings);
    let doc = pdfium
        .load_pdf_from_file(pdf_path, None)
        .map_err(|e| WinPrintError::Api(format!("PDF load failed: {e}")))?;

    let wide_doc = to_wide(&options.doc_title);
    let doc_info = DOCINFOW {
        cbSize: std::mem::size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(wide_doc.as_ptr()),
        lpszOutput: PCWSTR::null(),
        lpszDatatype: PCWSTR::null(),
        fwType: 0,
    };

    let spooler_job_id = unsafe { StartDocW(hdc, &doc_info) };
    if spooler_job_id <= 0 {
        return Err(WinPrintError::Api("StartDocW failed".into()));
    }

    let mut pages_printed = 0u32;
    for page in doc.pages().iter() {
        let width_in = page.width().value as f64 / 72.0;
        let target_w = (width_in * dpi_x as f64).round().max(100.0) as i32;
        let cfg = PdfRenderConfig::new().set_target_width(target_w);
        let bitmap = page
            .render_with_config(&cfg)
            .map_err(|e| WinPrintError::Api(format!("Page render failed: {e}")))?;

        let rgba = bitmap.as_image().to_rgba8();
        let img_w = rgba.width() as i32;
        let img_h = rgba.height() as i32;

        // Convert RGBA -> BGRA for Windows GDI 32-bit DIB
        let mut bgra = rgba.into_raw();
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: img_w,
                biHeight: -img_h, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [Default::default()],
        };

        unsafe {
            if StartPage(hdc) <= 0 {
                let _ = EndDoc(hdc);
                return Err(WinPrintError::Api("StartPage failed".into()));
            }
            let copied = StretchDIBits(
                hdc,
                0,
                0,
                horz_res,
                vert_res,
                0,
                0,
                img_w,
                img_h,
                Some(bgra.as_ptr() as *const _),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            let _ = EndPage(hdc);
            if copied == 0 {
                let _ = EndDoc(hdc);
                return Err(WinPrintError::Api("StretchDIBits failed".into()));
            }
        }
        pages_printed += 1;
    }

    unsafe {
        let _ = EndDoc(hdc);
    }

    Ok(DispatchReceipt {
        spooler_job_id: spooler_job_id as u32,
        pages_printed,
    })
}
