# Third-party parts

Shipped in this repository under their own licences:

| Path | What | Licence |
|---|---|---|
| `vendor/bevy_mod_openxr` | bevy_mod_openxr 0.6.0 with local changes | MIT or Apache-2.0 |
| `xr/fauri-shell-xr/android/libs/*/libopenxr_loader.so` | Khronos OpenXR loader | Apache-2.0 |

Not shipped: the Epic Online Services SDK. `fauri-online-eos` loads it at run time; get it from
Epic under their licence.

`closed/` is not under this repository's MIT licence at all. See `closed/README.md`.
