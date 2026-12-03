use super::Layout;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
use tauri::{WebviewWindow, webview::PlatformWebview};
use tokio::sync::oneshot;

type Reply = oneshot::Sender<Result<(), String>>;

pub async fn write(
    window: &WebviewWindow,
    path: PathBuf,
    layout: Layout,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Export cancelled".into());
    }
    let (send, receive) = oneshot::channel();
    window
        .with_webview(move |view| save(view, path, layout, send))
        .map_err(|error| error.to_string())?;
    receive.await.map_err(|error| error.to_string())?
}

#[cfg(target_os = "macos")]
fn save(view: PlatformWebview, path: PathBuf, layout: Layout, reply: Reply) {
    use std::ffi::{CString, c_char, c_void};

    unsafe extern "C" {
        fn jot_export_pdf(
            view: *mut c_void,
            path: *const c_char,
            width: f64,
            height: f64,
            reply: *mut c_void,
            complete: extern "C" fn(*mut c_void, bool),
        ) -> bool;
    }

    extern "C" fn complete(reply: *mut c_void, generated: bool) {
        // Either the native completion or dispatch failure takes the box, exactly once.
        let reply = unsafe { Box::from_raw(reply.cast::<Reply>()) };
        let result = generated
            .then_some(())
            .ok_or_else(|| "Could not generate a PDF".to_owned());
        let _ = reply.send(result);
    }

    let Ok(path) = CString::new(path.as_os_str().as_encoded_bytes()) else {
        let _ = reply.send(Err("Invalid PDF path".into()));
        return;
    };
    let reply = Box::into_raw(Box::new(reply)).cast();
    // This callback runs on the UI thread with the WKWebView live.
    let started = unsafe {
        jot_export_pdf(
            view.inner().cast(),
            path.as_ptr(),
            layout.width,
            layout.height,
            reply,
            complete,
        )
    };
    if !started {
        complete(reply, false);
    }
}

#[cfg(windows)]
fn save(view: PlatformWebview, path: PathBuf, layout: Layout, reply: Reply) {
    use std::{
        os::windows::ffi::OsStrExt,
        sync::{Arc, Mutex},
    };
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PRINT_ORIENTATION_LANDSCAPE, COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT,
            ICoreWebView2_7, ICoreWebView2Environment6,
        },
        PrintToPdfCompletedHandler,
    };
    use windows_core::{Interface, PCWSTR};

    const MILLIMETERS_PER_INCH: f64 = 25.4;
    let reply = Arc::new(Mutex::new(Some(reply)));
    let pending = reply.clone();
    let write = || -> windows_core::Result<()> {
        let core: ICoreWebView2_7 = unsafe { view.controller().CoreWebView2()? }.cast()?;
        let environment: ICoreWebView2Environment6 = view.environment().cast()?;
        let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let callback = PrintToPdfCompletedHandler::create(Box::new(move |error, generated| {
            let outcome = error.map_err(|error| error.to_string()).and_then(|()| {
                generated
                    .then_some(())
                    .ok_or_else(|| "Could not generate a PDF".into())
            });
            if let Some(reply) = pending.lock().unwrap().take() {
                let _ = reply.send(outcome);
            }
            Ok(())
        }));
        unsafe {
            let settings = environment.CreatePrintSettings()?;
            settings.SetPageWidth(layout.width.min(layout.height) / MILLIMETERS_PER_INCH)?;
            settings.SetPageHeight(layout.width.max(layout.height) / MILLIMETERS_PER_INCH)?;
            settings.SetOrientation(if layout.width > layout.height {
                COREWEBVIEW2_PRINT_ORIENTATION_LANDSCAPE
            } else {
                COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT
            })?;
            settings.SetMarginTop(0.0)?;
            settings.SetMarginBottom(0.0)?;
            settings.SetMarginLeft(0.0)?;
            settings.SetMarginRight(0.0)?;
            settings.SetShouldPrintHeaderAndFooter(false)?;
            settings.SetShouldPrintBackgrounds(true)?;
            core.PrintToPdf(PCWSTR(file.as_ptr()), &settings, &callback)
        }
    };
    if let Err(error) = write() {
        if let Some(reply) = reply.lock().unwrap().take() {
            let _ = reply.send(Err(error.to_string()));
        }
    }
}

#[cfg(target_os = "linux")]
fn file_printer() -> Option<String> {
    use gtk::glib::{ffi::gboolean, gobject_ffi};
    use std::ffi::{CStr, c_char, c_void};

    // GTK's Unix printing APIs are not exposed by gtk-rs. The file backend's
    // printer name is localized, so identify it by its GObject type.
    #[link(name = "gtk-3")]
    unsafe extern "C" {
        fn gtk_enumerate_printers(
            callback: unsafe extern "C" fn(*mut c_void, *mut c_void) -> gboolean,
            data: *mut c_void,
            destroy: Option<extern "C" fn(*mut c_void)>,
            wait: gboolean,
        );
        fn gtk_printer_get_backend(printer: *mut c_void) -> *mut gobject_ffi::GTypeInstance;
        fn gtk_printer_get_name(printer: *mut c_void) -> *const c_char;
    }

    unsafe extern "C" fn find(printer: *mut c_void, data: *mut c_void) -> gboolean {
        // GTK provides a live printer and invokes this only during enumeration.
        unsafe {
            let backend = gtk_printer_get_backend(printer);
            if backend.is_null()
                || CStr::from_ptr(gobject_ffi::g_type_name_from_instance(backend)).to_bytes()
                    != b"GtkPrintBackendFile"
            {
                return 0;
            }
            *data.cast::<Option<String>>() = CStr::from_ptr(gtk_printer_get_name(printer))
                .to_str()
                .ok()
                .map(str::to_owned);
        }
        1
    }

    let mut name = None;
    // wait=true ensures the callback cannot outlive the stack slot.
    unsafe { gtk_enumerate_printers(find, (&mut name as *mut Option<String>).cast(), None, 1) };
    name
}

#[cfg(target_os = "linux")]
fn save(view: PlatformWebview, path: PathBuf, layout: Layout, reply: Reply) {
    use std::{cell::RefCell, rc::Rc};
    use webkit2gtk::{PrintOperation, prelude::*};

    let Ok(output) = tauri::Url::from_file_path(&path) else {
        let _ = reply.send(Err("Invalid PDF path".into()));
        return;
    };
    let Some(printer) = file_printer() else {
        let _ = reply.send(Err("GTK file output is unavailable".into()));
        return;
    };
    let print = PrintOperation::new(&view.inner());
    let settings = gtk::PrintSettings::new();
    settings.set_printer(&printer);
    settings.set("output-file-format", Some("pdf"));
    settings.set("output-uri", Some(output.as_str()));
    let setup = gtk::PageSetup::new();
    let paper = gtk::PaperSize::new_custom(
        "jotiva",
        "Jotiva",
        layout.width,
        layout.height,
        gtk::Unit::Mm,
    );
    setup.set_paper_size(&paper);
    setup.set_top_margin(0.0, gtk::Unit::Mm);
    setup.set_right_margin(0.0, gtk::Unit::Mm);
    setup.set_bottom_margin(0.0, gtk::Unit::Mm);
    setup.set_left_margin(0.0, gtk::Unit::Mm);
    print.set_print_settings(&settings);
    print.set_page_setup(&setup);
    let failure = Rc::new(RefCell::new(None));
    let failed = failure.clone();
    print.connect_failed(move |_, error| {
        *failed.borrow_mut() = Some(error.to_string());
    });
    let done = Rc::new(RefCell::new(Some((print.clone(), reply))));
    let completed = done.clone();
    print.connect_finished(move |_| {
        if let Some((_, reply)) = completed.borrow_mut().take() {
            let result = failure.borrow_mut().take().map_or(Ok(()), Err);
            let _ = reply.send(result);
        }
    });
    // Release the operation and sender even if the finish signal never arrives.
    gtk::glib::timeout_add_local_once(super::PDF_RENDER_TIMEOUT, move || {
        if let Some((_, reply)) = done.borrow_mut().take() {
            let _ = reply.send(Err("PDF renderer timed out".into()));
        }
    });
    print.print();
}
