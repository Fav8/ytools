//! Fake external tool for integration and E2E tests.
//!
//! Copied in a temp `bin` dir under the real tool's name (yt-dlp.exe, whisper-cli.exe...) and
//! driven by the JSON scenario in `FAKE_TOOL_SCENARIO`:
//!
//! ```json
//! { "log": "C:/tmp/calls.jsonl",              // optional: append every argv as a JSON line
//!   "rules": [
//!     { "program": "deno",                      // optional: only when invoked as deno(.exe)
//!       "when": ["-J"],                         // all these args must be present (first match wins)
//!       "stdout": ["line", "..."], "stdout_file": "path",   // printed to stdout
//!       "stderr": ["..."],                      // printed to stderr
//!       "delay_ms": 0,                          // pause between output lines
//!       "write_o": { "suffix": "it-orig.json3", "from": "path" },  // writes the file yt-dlp would write for `-o`
//!       "write_home": { "name": "x.mp4", "from": "path" },  // writes a finished download in the `-P home:` folder
//!       "write_temp": "x.part",                 // writes a partial file in the `-P temp:` folder
//!       "child_heartbeat": "path",              // starts a child process that keeps appending to this file
//!       "touch_last": false,                    // create the file named by the last argument (ffmpeg output)
//!       "hang": false,                          // sleep "forever" after the output (for cancellation tests)
//!       "crash": false,                         // abort instead of exiting
//!       "exit": 0 } ] }
//! ```

use serde_json::Value;
use std::io::Write;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, path] = args.as_slice()
        && flag == "--heartbeat"
    {
        heartbeat(path);
    }
    let scenario_path = std::env::var("FAKE_TOOL_SCENARIO").expect("FAKE_TOOL_SCENARIO not set");
    let scenario: Value = serde_json::from_str(&std::fs::read_to_string(&scenario_path).unwrap()).unwrap();

    if let Some(log) = scenario.get("log").and_then(Value::as_str) {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(log).unwrap();
        // One write per line: several fake tools may run concurrently and append to the same log.
        let line = format!("{}\n", serde_json::to_string(&args).unwrap());
        f.write_all(line.as_bytes()).unwrap();
    }

    let program = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let rules = scenario.get("rules").and_then(Value::as_array).cloned().unwrap_or_default();
    let rule = rules.iter().find(|r| {
        r.get("program").and_then(Value::as_str).is_none_or(|p| p == program)
            && r.get("when")
                .and_then(Value::as_array)
                .map(|w| w.iter().filter_map(Value::as_str).all(|needle| args.iter().any(|a| a == needle)))
                .unwrap_or(true)
    });
    let Some(rule) = rule else {
        eprintln!("fake-tool: no rule matches {args:?}");
        std::process::exit(97);
    };

    let delay = Duration::from_millis(rule.get("delay_ms").and_then(Value::as_u64).unwrap_or(0));
    let lines = |key: &str| -> Vec<String> {
        rule.get(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default()
    };

    if let Some(path) = rule.get("write_o") {
        let o = args.iter().position(|a| a == "-o").and_then(|i| args.get(i + 1)).expect("no -o argument");
        let suffix = path["suffix"].as_str().unwrap();
        let target = o.replace("%(ext)s", suffix);
        std::fs::copy(path["from"].as_str().unwrap(), target).unwrap();
    }

    let dir_arg = |prefix: &str| {
        std::path::PathBuf::from(args.iter().find_map(|a| a.strip_prefix(prefix)).expect("missing -P argument"))
    };
    if let Some(home) = rule.get("write_home") {
        let target = dir_arg("home:").join(home["name"].as_str().unwrap());
        std::fs::copy(home["from"].as_str().unwrap(), target).unwrap();
    }
    if let Some(name) = rule.get("write_temp").and_then(Value::as_str) {
        std::fs::write(dir_arg("temp:").join(name), b"partial").unwrap();
    }
    if let Some(path) = rule.get("child_heartbeat").and_then(Value::as_str) {
        // Like the real yt-dlp.exe, whose launcher runs the program in a second process.
        #[allow(clippy::zombie_processes)] // outliving this process is the point
        let _child =
            std::process::Command::new(std::env::current_exe().unwrap()).args(["--heartbeat", path]).spawn().unwrap();
    }

    if rule.get("touch_last").and_then(Value::as_bool).unwrap_or(false) {
        std::fs::write(args.last().expect("no arguments"), b"RIFF fake wav").unwrap();
    }

    let mut out = std::io::stdout();
    if let Some(file) = rule.get("stdout_file").and_then(Value::as_str) {
        out.write_all(&std::fs::read(file).unwrap()).unwrap();
    }
    let mut err = std::io::stderr();
    for line in lines("stderr") {
        writeln!(err, "{line}").unwrap();
        err.flush().unwrap();
        std::thread::sleep(delay);
    }
    for line in lines("stdout") {
        writeln!(out, "{line}").unwrap();
        out.flush().unwrap();
        std::thread::sleep(delay);
    }

    if rule.get("hang").and_then(Value::as_bool).unwrap_or(false) {
        std::thread::sleep(Duration::from_secs(600));
    }
    if rule.get("crash").and_then(Value::as_bool).unwrap_or(false) {
        std::process::abort();
    }
    std::process::exit(rule.get("exit").and_then(Value::as_i64).unwrap_or(0) as i32);
}

/// Appends to `path` for 20 seconds, so a test can tell whether this process is still alive.
fn heartbeat(path: &str) -> ! {
    for _ in 0..400 {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        f.write_all(b".").unwrap();
        drop(f);
        std::thread::sleep(Duration::from_millis(50));
    }
    std::process::exit(0);
}
