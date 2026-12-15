//! Where the application's files are.

use std::path::PathBuf;

/// The assets folder: `assets` next to the executable, else `dev_assets` (development on a PC).
/// Android ignores it and reads straight from the APK.
pub(crate) fn asset_dir(dev_assets: &str) -> String {
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("assets")))
        .filter(|dir| dir.is_dir());
    match beside_exe {
        Some(dir) => dir.to_string_lossy().into_owned(),
        None => dev_assets.to_owned(),
    }
}

/// A folder for the application's own data (downloaded content, say): the app's private files
/// on Android (`folder` is not needed there), `folder` in the user's local application data
/// elsewhere.
pub fn data_dir(folder: &str) -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        let _ = folder;
        bevy::android::ANDROID_APP.get()?.internal_data_path()
    }
    #[cfg(not(target_os = "android"))]
    {
        let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME"))?;
        Some(PathBuf::from(base).join(folder))
    }
}
