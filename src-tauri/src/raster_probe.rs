use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller3;
use windows::core::Interface;

// Keep the transparent pet window and its WebView on the same display scale.
// WebView2 can include the system text multiplier in its automatic scale.
pub fn apply(window: &WebviewWindow, dpi: f64) {
    if !dpi.is_finite() || dpi <= 0.0 {
        return;
    }
    let _ = window.with_webview(move |webview| {
        let result = (|| -> windows::core::Result<(f64, f64)> {
            unsafe {
                let controller = webview.controller().cast::<ICoreWebView2Controller3>()?;
                let mut before = 0.0;
                controller.RasterizationScale(&mut before)?;
                controller.SetShouldDetectMonitorScaleChanges(false)?;
                if let Err(error) = controller.SetRasterizationScale(dpi) {
                    let _ = controller.SetShouldDetectMonitorScaleChanges(true);
                    return Err(error);
                }
                let mut after = 0.0;
                controller.RasterizationScale(&mut after)?;
                Ok((before, after))
            }
        })();
        if let Some(path) = std::env::var_os("DESKTOP_PET_RASTER_LOG") {
            use std::io::Write;
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(file, "dpi={dpi} result={result:?}");
            }
        }
    });
}
