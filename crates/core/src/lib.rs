//! 纯 Rust 业务核心（零 UI 依赖）。

pub mod agent;
pub mod gemini_bridge;
pub mod git;
pub mod model;
pub mod pty;
pub mod scratch;
pub mod storage;
pub mod telemetry;

pub fn core_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_version_is_non_empty() {
        assert!(!core_version().is_empty());
    }
}
