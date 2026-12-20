//! Windows command-shim regression: a `.cmd` upstream in a directory with
//! spaces must launch, initialize, discover and execute through the gateway.
#![cfg(windows)]
use serde_json::Value;
use std::process::Command;

fn mcp2api() -> &'static str {
    env!("CARGO_BIN_EXE_mcp2api")
}

fn run(cfg: &std::path::Path, args: &[&str]) -> Value {
    let text = run_ok(cfg, args);
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("expected JSON from {args:?}: {e}; stdout={text}"))
}

fn run_ok(cfg: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new(mcp2api())
        .arg("--config")
        .arg(cfg)
        .args(args)
        .output()
        .expect("run mcp2api");
    assert!(
        out.status.success(),
        "mcp2api {args:?} failed: stdout={}; stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn shim_dir() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("shim dir");
    std::fs::create_dir_all(&dir).unwrap();
    tmp
}

fn write_shim(dir: &std::path::Path, extra: &str) -> std::path::PathBuf {
    let shim = dir.join("upstream.cmd");
    let body = format!(
        "@echo off\r\n{extra}\"{}\" sample-server\r\n",
        mcp2api().replace('%', "%%")
    );
    std::fs::write(&shim, body).unwrap();
    shim
}

fn config(path: &std::path::Path, shim: &std::path::Path, args: &[&str]) {
    let cfg = serde_json::json!({
        "servers": {"s": {"command": shim, "args": args, "trusted_local": true}}
    });
    std::fs::write(path, serde_json::to_vec(&cfg).unwrap()).unwrap();
}

#[test]
fn shim_in_spaced_directory_launches_and_runs() {
    let tmp = shim_dir();
    let args_file = tmp.path().join("args.txt");
    let shim = write_shim(
        &tmp.path().join("shim dir"),
        &format!("echo %* > \"{}\"\r\n", args_file.display()),
    );
    let cfg = tmp.path().join("cfg.json");
    config(&cfg, &shim, &["-y", "two words", "@scope/pkg"]);
    let check = run(&cfg, &["check"]);
    assert_eq!(check["ready"], true, "{check}");
    assert!(check["operations"].as_u64().unwrap() >= 1, "{check}");
    let args = std::fs::read_to_string(&args_file).unwrap();
    assert!(args.contains("-y"), "{args}");
    assert!(args.contains("two words"), "{args}");
    assert!(args.contains("@scope/pkg"), "{args}");

    let list = run(&cfg, &["list"]);
    let op = &list["operations"][0];
    let id = op["id"].as_str().unwrap();
    let rev = op["revision"].as_str().unwrap();
    run_ok(&cfg, &["grant", id, rev]);
    let out = run(
        &cfg,
        &[
            "call",
            id,
            "{}",
            "--view",
            r#"{"sort":"score","descending":true,"limit":2}"#,
        ],
    );
    assert_eq!(out["result"]["rows"].as_array().unwrap().len(), 2, "{out}");
}

#[test]
fn unsafe_arguments_are_rejected_before_launch() {
    let tmp = shim_dir();
    let shim = write_shim(&tmp.path().join("shim dir"), "");
    let cfg = tmp.path().join("cfg.json");
    config(&cfg, &shim, &["a&b"]);
    let check = run(&cfg, &["check"]);
    let health = check["health"]["s"].as_str().unwrap_or("");
    assert!(health.contains("cmd.exe"), "{check}");
    assert_eq!(check["ready"], false, "{check}");
}
