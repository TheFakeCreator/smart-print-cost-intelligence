pub mod gdi_dispatch;
pub use gdi_dispatch::WindowsGdiDispatcher;

use std::path::Path;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsPrinterInfo {
    pub name: String,
    pub driver_name: String,
    pub port_name: String,
}

#[derive(Debug, Error)]
pub enum WinPrintError {
    #[error("Windows print API error: {0}")]
    Api(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Unsupported platform: Windows print adapter requires Windows")]
    UnsupportedPlatform,
}

#[cfg(windows)]
pub fn list_printers() -> Result<Vec<WindowsPrinterInfo>, WinPrintError> {
    use windows::Win32::Graphics::Printing::{
        EnumPrintersW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_INFO_2W,
    };
    use windows::core::PCWSTR;

    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let mut needed = 0u32;
    let mut returned = 0u32;

    unsafe {
        let _ = EnumPrintersW(flags, PCWSTR::null(), 2, None, &mut needed, &mut returned);
    }
    if needed == 0 {
        return Ok(Vec::new());
    }

    let mut buffer = vec![0u8; needed as usize];
    let ok = unsafe {
        EnumPrintersW(
            flags,
            PCWSTR::null(),
            2,
            Some(&mut buffer),
            &mut needed,
            &mut returned,
        )
    };
    if ok.is_err() {
        return Err(WinPrintError::Api("EnumPrintersW failed".into()));
    }

    let infos = unsafe {
        std::slice::from_raw_parts(buffer.as_ptr() as *const PRINTER_INFO_2W, returned as usize)
    };

    let mut result = Vec::with_capacity(infos.len());
    for info in infos {
        let name = unsafe { info.pPrinterName.to_string().unwrap_or_default() };
        let driver_name = unsafe { info.pDriverName.to_string().unwrap_or_default() };
        let port_name = unsafe { info.pPortName.to_string().unwrap_or_default() };
        result.push(WindowsPrinterInfo {
            name,
            driver_name,
            port_name,
        });
    }
    Ok(result)
}

#[cfg(not(windows))]
pub fn list_printers() -> Result<Vec<WindowsPrinterInfo>, WinPrintError> {
    Err(WinPrintError::UnsupportedPlatform)
}

/// Forwards a captured PDF payload to a Windows printer queue via Winspool RAW/PDF submission.
/// Note: Drivers that do not accept raw PDF streams will require GDI bitmap rendering via PDFium in Phase 1.
#[cfg(windows)]
pub fn forward_pdf_raw(printer_name: &str, pdf_path: &Path, doc_title: &str) -> Result<u32, WinPrintError> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Graphics::Printing::{
        ClosePrinter, DOC_INFO_1W, EndDocPrinter, EndPagePrinter, OpenPrinterW, StartDocPrinterW,
        StartPagePrinter, WritePrinter,
    };
    use windows::core::{PCWSTR, PWSTR};

    let data = std::fs::read(pdf_path)?;
    let wide_printer: Vec<u16> = OsStr::new(printer_name).encode_wide().chain(Some(0)).collect();
    let mut wide_doc: Vec<u16> = OsStr::new(doc_title).encode_wide().chain(Some(0)).collect();
    let mut wide_datatype: Vec<u16> = OsStr::new("RAW").encode_wide().chain(Some(0)).collect();

    let mut handle = Default::default();
    unsafe {
        OpenPrinterW(PCWSTR(wide_printer.as_ptr()), &mut handle, None)
            .map_err(|e| WinPrintError::Api(format!("OpenPrinterW failed: {e}")))?;
    }

    let doc_info = DOC_INFO_1W {
        pDocName: PWSTR(wide_doc.as_mut_ptr()),
        pOutputFile: PWSTR::null(),
        pDatatype: PWSTR(wide_datatype.as_mut_ptr()),
    };

    let job_id = unsafe { StartDocPrinterW(handle, 1, &doc_info) };
    if job_id == 0 {
        unsafe { let _ = ClosePrinter(handle); }
        return Err(WinPrintError::Api("StartDocPrinterW failed".into()));
    }

    let res = unsafe {
        if !StartPagePrinter(handle).as_bool() {
            Err(WinPrintError::Api("StartPagePrinter failed".into()))
        } else {
            let mut written = 0u32;
            let ok = WritePrinter(
                handle,
                data.as_ptr() as *const _,
                data.len() as u32,
                &mut written,
            );
            let _ = EndPagePrinter(handle);
            if !ok.as_bool() || written as usize != data.len() {
                Err(WinPrintError::Api("WritePrinter failed or incomplete".into()))
            } else {
                Ok(job_id)
            }
        }
    };

    unsafe {
        let _ = EndDocPrinter(handle);
        let _ = ClosePrinter(handle);
    }
    res
}

#[cfg(not(windows))]
pub fn forward_pdf_raw(_printer_name: &str, _pdf_path: &Path, _doc_title: &str) -> Result<u32, WinPrintError> {
    Err(WinPrintError::UnsupportedPlatform)
}

/// Opens the native Windows Printer Properties / DocumentProperties dialog for a physical queue.
#[cfg(windows)]
pub fn open_printer_properties(printer_name: &str) -> Result<(), WinPrintError> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Graphics::Printing::{
        ClosePrinter, DocumentPropertiesW, OpenPrinterW, PRINTER_HANDLE,
    };
    use windows::core::{PCWSTR, PWSTR};

    const DM_IN_PROMPT: u32 = 4;

    let mut wide: Vec<u16> = OsStr::new(printer_name).encode_wide().chain(Some(0)).collect();
    let mut handle = PRINTER_HANDLE::default();
    unsafe {
        OpenPrinterW(PCWSTR(wide.as_ptr()), &mut handle, None)
            .map_err(|e| WinPrintError::Api(format!("OpenPrinterW failed: {e}")))?;
        let _ = DocumentPropertiesW(None, handle, PWSTR(wide.as_mut_ptr()), None, None, DM_IN_PROMPT);
        let _ = ClosePrinter(handle);
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn open_printer_properties(_printer_name: &str) -> Result<(), WinPrintError> {
    Err(WinPrintError::UnsupportedPlatform)
}
