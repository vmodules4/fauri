//! Quitting from inside the headset (the application's quit, or the `quit=` debug flag).
//!
//! The game asks to quit with `AppExit`. Left alone, Bevy leaves its main loop in that same
//! frame: the OpenXR session is never ended and the Android activity is never closed, so when
//! Horizon OS pauses the activity it waits for a native thread that is gone, reports "not
//! responding" (an ANR, shown as a crash) and kills the process ten seconds later. Instead the
//! `AppExit` is held back while the session ends and the activity closes.

use bevy::prelude::*;
use bevy::window::AppLifecycle;
use bevy_mod_xr::session::{XrRequestExitMessage, XrState};

/// Quit anyway if the runtime or the activity does not get there in this time.
const TIMEOUT_SECONDS: f32 = 3.0;

pub struct QuitPlugin;

impl Plugin for QuitPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Quitting>()
            .add_systems(Update, step)
            // Last: after everything that may ask to quit, before the runner looks.
            .add_systems(Last, hold_app_exit);
    }
}

#[derive(Resource, Default)]
struct Quitting {
    /// When the quit was asked for (real time), while quitting.
    since: Option<f32>,
    activity_closing: bool,
}

/// Turns an `AppExit` into the start of an orderly quit.
fn hold_app_exit(
    mut exits: ResMut<Messages<AppExit>>,
    mut quitting: ResMut<Quitting>,
    time: Res<Time<Real>>,
    state: Option<Res<XrState>>,
    mut request_exit: MessageWriter<XrRequestExitMessage>,
) {
    if exits.is_empty() {
        return;
    }
    exits.clear();
    if quitting.since.is_none() {
        quitting.since = Some(time.elapsed_secs());
        if state.is_some_and(|state| session_open(*state)) {
            info!("quit: ending the XR session");
            request_exit.write_default();
        }
    }
}

/// Session ended -> close the activity -> once Android has paused it, end the process.
fn step(mut quitting: ResMut<Quitting>, time: Res<Time<Real>>, state: Option<Res<XrState>>, mut lifecycle: MessageReader<AppLifecycle>) {
    let Some(since) = quitting.since else {
        return;
    };
    let late = time.elapsed_secs() - since > TIMEOUT_SECONDS;
    let paused = lifecycle.read().any(|event| matches!(event, AppLifecycle::WillSuspend | AppLifecycle::Suspended));
    if !quitting.activity_closing {
        if state.is_some_and(|state| session_open(*state)) && !late {
            return;
        }
        info!("quit: XR session over, closing the activity");
        quitting.activity_closing = true;
        if close_activity() {
            return;
        }
    }
    if paused || late || !cfg!(target_os = "android") {
        info!("quit: done");
        end_process();
    }
}

/// The activity is finishing and its thread no longer waits on this one, so the process can
/// end. On Android without running library destructors: `exit()` tears the audio engine down
/// while its `AudioTrack` thread is still running, which aborts (and reads as a crash).
fn end_process() -> ! {
    #[cfg(target_os = "android")]
    // SAFETY: `_exit` ends the process at once; nothing is expected to run after it.
    unsafe {
        libc::_exit(0)
    }
    #[cfg(not(target_os = "android"))]
    std::process::exit(0)
}

fn session_open(state: XrState) -> bool {
    matches!(state, XrState::Idle | XrState::Ready | XrState::Running | XrState::Stopping)
}

/// Asks Android to finish the activity. True if that was done (the quit then waits for the
/// pause it causes).
#[cfg(target_os = "android")]
fn close_activity() -> bool {
    use std::ptr::{null, null_mut};

    let Some(app) = bevy::android::ANDROID_APP.get() else {
        return false;
    };
    let vm = app.vm_as_ptr() as *mut jni_sys::JavaVM;
    // The Java `Activity` object (not an `ANativeActivity`).
    let activity = app.activity_as_ptr() as jni_sys::jobject;
    // SAFETY: `vm` and `activity` are the process's live JavaVM and activity (global
    // reference), as android-activity hands them out. `Activity.finish()` may be called from
    // any thread; this one is attached to the VM first.
    unsafe {
        let mut env: *mut jni_sys::JNIEnv = null_mut();
        let attached = (**vm).AttachCurrentThread.is_some_and(|attach| {
            attach(vm, (&raw mut env).cast(), null_mut()) == jni_sys::JNI_OK
        });
        if !attached || env.is_null() {
            return false;
        }
        let functions = &**env;
        let (Some(class_of), Some(method_id), Some(call)) =
            (functions.GetObjectClass, functions.GetMethodID, functions.CallVoidMethodA)
        else {
            return false;
        };
        let finish = method_id(env, class_of(env, activity), c"finish".as_ptr(), c"()V".as_ptr());
        if finish.is_null() {
            if let Some(clear) = functions.ExceptionClear {
                clear(env);
            }
            return false;
        }
        call(env, activity, finish, null());
    }
    true
}

#[cfg(not(target_os = "android"))]
fn close_activity() -> bool {
    false
}
