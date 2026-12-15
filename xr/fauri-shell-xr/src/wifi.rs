//! Wi-Fi multicast lock for LAN discovery on Android. The Wi-Fi stack of a headset may filter
//! out packets not addressed to the device (UDP broadcast and multicast announcements of hosted
//! games) to save power; holding a `WifiManager.MulticastLock` keeps them coming. Needs the
//! `android.permission.CHANGE_WIFI_MULTICAST_STATE` permission in the manifest; elsewhere this
//! does nothing.

/// Acquires a Wi-Fi multicast lock held until the process ends (Android); logs a warning and
/// carries on when the platform refuses. Call once, from a game that scans the LAN.
pub fn hold_multicast_lock() {
    #[cfg(target_os = "android")]
    match android::acquire() {
        Ok(()) => bevy::log::info!("wifi: multicast lock held (LAN discovery)"),
        Err(step) => bevy::log::warn!("wifi: no multicast lock ({step}); LAN discovery may miss hosts"),
    }
}

#[cfg(target_os = "android")]
mod android {
    use std::ffi::CStr;
    use std::ptr::null_mut;

    use jni_sys::{JNI_FALSE, JNI_OK, JNIEnv, jobject, jvalue};

    /// `Context.getSystemService("wifi").createMulticastLock(..)`, not reference counted,
    /// acquired, and kept by a global reference that is never released.
    pub fn acquire() -> Result<(), &'static str> {
        let app = bevy::android::ANDROID_APP.get().ok_or("no Android app")?;
        let vm = app.vm_as_ptr() as *mut jni_sys::JavaVM;
        let activity = app.activity_as_ptr() as jobject;
        // SAFETY: `vm` and `activity` are the process's live JavaVM and activity (global
        // reference), as android-activity hands them out; this thread is attached first, and
        // every call's result is checked before it is used.
        unsafe {
            let mut env: *mut JNIEnv = null_mut();
            let attached = (**vm).AttachCurrentThread.is_some_and(|attach| attach(vm, (&raw mut env).cast(), null_mut()) == JNI_OK);
            if !attached || env.is_null() {
                return Err("cannot attach to the VM");
            }
            let result = lock(env, activity);
            let functions = &**env;
            if functions.ExceptionCheck.is_some_and(|check| check(env) != 0)
                && let Some(clear) = functions.ExceptionClear
            {
                clear(env);
            }
            result
        }
    }

    unsafe fn lock(env: *mut JNIEnv, activity: jobject) -> Result<(), &'static str> {
        unsafe {
            let wifi_name = string(env, c"wifi")?;
            let wifi = call_object(env, activity, c"getSystemService", c"(Ljava/lang/String;)Ljava/lang/Object;", wifi_name)?;
            let tag = string(env, c"fauri-net-lan")?;
            let lock = call_object(env, wifi, c"createMulticastLock", c"(Ljava/lang/String;)Landroid/net/wifi/WifiManager$MulticastLock;", tag)?;
            call_void(env, lock, c"setReferenceCounted", c"(Z)V", jvalue { z: JNI_FALSE })?;
            call_void(env, lock, c"acquire", c"()V", jvalue { l: null_mut() })?;
            let global = (**env).NewGlobalRef.ok_or("NewGlobalRef")?;
            global(env, lock);
            Ok(())
        }
    }

    unsafe fn string(env: *mut JNIEnv, text: &CStr) -> Result<jobject, &'static str> {
        unsafe {
            let new = (**env).NewStringUTF.ok_or("NewStringUTF")?;
            let string = new(env, text.as_ptr());
            if string.is_null() { Err("NewStringUTF") } else { Ok(string) }
        }
    }

    unsafe fn method(env: *mut JNIEnv, object: jobject, name: &CStr, signature: &CStr) -> Result<jni_sys::jmethodID, &'static str> {
        unsafe {
            let functions = &**env;
            let (Some(class_of), Some(method_id)) = (functions.GetObjectClass, functions.GetMethodID) else {
                return Err("GetMethodID");
            };
            let id = method_id(env, class_of(env, object), name.as_ptr(), signature.as_ptr());
            if id.is_null() { Err("method not found") } else { Ok(id) }
        }
    }

    unsafe fn call_object(env: *mut JNIEnv, object: jobject, name: &CStr, signature: &CStr, arg: jobject) -> Result<jobject, &'static str> {
        unsafe {
            let id = method(env, object, name, signature)?;
            let call = (**env).CallObjectMethodA.ok_or("CallObjectMethodA")?;
            let result = call(env, object, id, &jvalue { l: arg });
            if result.is_null() || thrown(env) { Err("call failed") } else { Ok(result) }
        }
    }

    unsafe fn call_void(env: *mut JNIEnv, object: jobject, name: &CStr, signature: &CStr, arg: jvalue) -> Result<(), &'static str> {
        unsafe {
            let id = method(env, object, name, signature)?;
            let call = (**env).CallVoidMethodA.ok_or("CallVoidMethodA")?;
            call(env, object, id, &arg);
            if thrown(env) { Err("call failed") } else { Ok(()) }
        }
    }

    unsafe fn thrown(env: *mut JNIEnv) -> bool {
        unsafe { (**env).ExceptionCheck.is_some_and(|check| check(env) != 0) }
    }
}
