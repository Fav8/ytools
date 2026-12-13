use serde::Serialize;

/// Platforms ytools ships for. Decided at compile time: each installer is native.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    WindowsX64,
    WindowsArm64,
    MacArm64,
    Unsupported,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(all(windows, target_arch = "x86_64")) {
            Platform::WindowsX64
        } else if cfg!(all(windows, target_arch = "aarch64")) {
            Platform::WindowsArm64
        } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            Platform::MacArm64
        } else {
            Platform::Unsupported
        }
    }
}
