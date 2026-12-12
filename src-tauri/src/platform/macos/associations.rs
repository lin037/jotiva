use super::ffi::{free, to_cstring};
use crate::platform::associations::{Association, group_to_change, groups};
use std::ffi::{CStr, c_char, c_void};

unsafe extern "C" {
    fn jot_default_app(uti: *const c_char, own: *mut bool, available: *mut bool) -> *mut c_char;
    fn jot_set_default_app(
        uti: *const c_char,
        context: *mut c_void,
        done: extern "C" fn(*mut c_void, *const c_char),
    );
}

type Reply = tokio::sync::oneshot::Sender<Result<(), String>>;

extern "C" fn complete(context: *mut c_void, error: *const c_char) {
    // AppKit completes exactly once, including cancellation by the user.
    let reply = unsafe { Box::from_raw(context.cast::<Reply>()) };
    let result = if error.is_null() {
        Ok(())
    } else {
        Err(unsafe { CStr::from_ptr(error) }
            .to_string_lossy()
            .into_owned())
    };
    let _ = reply.send(result);
}

pub(crate) async fn file_associations(change: Option<String>) -> Result<Vec<Association>, String> {
    let groups = groups();
    let change = group_to_change(&groups, change.as_deref())?;
    let types = groups
        .iter()
        .map(|group| {
            let uti = group
                .content_types
                .as_deref()
                .and_then(|types| types.first())
                .ok_or("Missing content type")?;
            to_cstring(uti)
        })
        .collect::<Result<Vec<_>, String>>()?;
    if let Some(index) = change {
        let uti = types[index].clone();
        let (send, receive) = tokio::sync::oneshot::channel::<Result<(), String>>();
        crate::windows::on_main_thread(move || {
            unsafe {
                jot_set_default_app(uti.as_ptr(), Box::into_raw(Box::new(send)).cast(), complete)
            };
            Ok(())
        })
        .await?;
        receive.await.map_err(|e| e.to_string())??;
    }
    crate::windows::on_main_thread(move || {
        Ok(groups
            .into_iter()
            .zip(types)
            .map(|(group, uti)| {
                let (mut is_default, mut available) = (false, false);
                let name =
                    unsafe { jot_default_app(uti.as_ptr(), &mut is_default, &mut available) };
                let current = (!name.is_null()).then(|| unsafe {
                    let value = CStr::from_ptr(name).to_string_lossy().into_owned();
                    free(name.cast());
                    value
                });
                Association {
                    extensions: group.ext.into_iter().map(|ext| ext.0).collect(),
                    current,
                    is_default,
                    available,
                }
            })
            .collect())
    })
    .await
}
