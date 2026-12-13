//! Helpers to run the real services against the fake tool.

#![allow(dead_code)]

use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use ytools_lib::service::Services;
use ytools_lib::tools::Tool;

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
}

/// A temp `bin` directory where the fake tool is installed under real tool names.
pub struct FakeTools {
    pub dir: tempfile::TempDir,
    scenario: PathBuf,
    pub log: PathBuf,
}

impl FakeTools {
    pub fn new(tools: &[Tool]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for tool in tools {
            let target = dir.path().join(tool.relative_path());
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::copy(env!("CARGO_BIN_EXE_fake-tool"), target).unwrap();
        }
        let scenario = dir.path().join("scenario.json");
        let log = dir.path().join("calls.jsonl");
        Self { dir, scenario, log }
    }

    /// Sets the rules every fake tool will follow.
    pub fn scenario(&self, rules: Value) -> &Self {
        let doc = json!({ "log": self.log, "rules": rules });
        std::fs::write(&self.scenario, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        self
    }

    pub fn services(&self) -> Services {
        Services {
            bin_dirs: vec![self.dir.path().to_path_buf()],
            tool_env: vec![(OsString::from("FAKE_TOOL_SCENARIO"), self.scenario.clone().into_os_string())],
        }
    }

    /// Every argv the fake tools were called with, in order.
    pub fn calls(&self) -> Vec<Vec<String>> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
}
