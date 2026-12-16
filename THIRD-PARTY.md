# Third-party parts

Shipped in this repository under their own licences:

| Path | What | Licence |
|---|---|---|
| `vendor/bevy_mod_openxr` | bevy_mod_openxr 0.6.0 with local changes | MIT or Apache-2.0 |
| `xr/fauri-shell-xr/android/libs/arm64-v8a/libopenxr_loader.so` | Khronos OpenXR loader 1.1.65, unchanged, from `openxr_loader_for_android-1.1.65.aar` of the [OpenXR-SDK-Source release](https://github.com/KhronosGroup/OpenXR-SDK-Source/releases/tag/release-1.1.65) | Apache-2.0 or MIT; text in `android/libs/LICENSE-openxr-loader.txt` |

Nothing here is derived from the Meta or Epic SDKs: those integrations are separate plugins in
their own repositories (see "Plugins" in `README.md`).
