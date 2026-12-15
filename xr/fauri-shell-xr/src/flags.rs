//! Bring-up and benchmark switches, comma separated: on Android a system property
//! (`adb shell setprop <XrShell::flags_property> nogame,msaa=2`), elsewhere an environment
//! variable (`XrShell::flags_env`). The shell reads its own; the game hook gets the rest.

use std::str::FromStr;

use bevy::prelude::*;

pub struct Flags(String);

impl Flags {
    /// The flags as given (`a,b=1`), for tests and tools.
    pub fn new(flags: impl Into<String>) -> Self {
        Self(flags.into())
    }

    pub(crate) fn read(property: &str, env: &str) -> Self {
        #[cfg(target_os = "android")]
        let flags = {
            let _ = env;
            let name = std::ffi::CString::new(property).expect("property name");
            let mut value = [0u8; 92];
            // SAFETY: the buffer is PROP_VALUE_MAX bytes, as the call requires.
            let len = unsafe { libc::__system_property_get(name.as_ptr(), value.as_mut_ptr().cast()) };
            String::from_utf8_lossy(&value[..len.max(0) as usize]).into_owned()
        };
        #[cfg(not(target_os = "android"))]
        let flags = {
            let _ = property;
            std::env::var(env).unwrap_or_default()
        };
        if !flags.is_empty() {
            info!("debug flags: {flags}");
        }
        Self(flags)
    }

    pub fn has(&self, flag: &str) -> bool {
        self.0.split(',').any(|f| f == flag)
    }

    /// `key=<value>`.
    pub fn value<T: FromStr>(&self, key: &str) -> Option<T> {
        self.0.split(',').find_map(|flag| flag.strip_prefix(key)?.strip_prefix('=')?.parse().ok())
    }

    /// Every `<prefix><rest>`: the rests.
    pub fn all(&self, prefix: &str) -> Vec<String> {
        self.0.split(',').filter_map(|f| f.strip_prefix(prefix)).map(str::to_owned).collect()
    }
}
