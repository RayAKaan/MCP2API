//! Fail-closed, local Linux stdio launcher. No in-process evaluation of agent code.
use super::*;
use std::io::Write;
pub fn child(bin: &str, s: &Server) -> Result<(Command, Option<tempfile::NamedTempFile>)> {
    if s.trusted_local {
        let mut c = Command::new(bin);
        c.env_clear().args(&s.args);
        let mut keys: Vec<String> = std::iter::once("PATH".to_string())
            .chain(s.env.iter().cloned())
            .collect();
        if cfg!(windows) {
            for k in [
                "SystemRoot",
                "WINDIR",
                "ComSpec",
                "SystemDrive",
                "TEMP",
                "TMP",
            ] {
                if std::env::var_os(k).is_some() && !keys.iter().any(|x| x.eq_ignore_ascii_case(k))
                {
                    keys.push(k.to_string());
                }
            }
        }
        for k in keys {
            ensure!(
                !k.eq_ignore_ascii_case("MCP2API_TOKEN"),
                "reserved variable"
            );
            let val =
                std::env::var_os(&k).with_context(|| format!("server variable missing: {k}"))?;
            c.env(&k, val);
        }
        return Ok((c, None));
    }
    ensure!(s.env.is_empty(), "no credentials in sandbox");
    ensure!(
        cfg!(all(target_os = "linux", target_arch = "x86_64")),
        "sandbox requires Linux x86-64"
    );
    let path = Path::new(bin).canonicalize()?;
    ensure!(path.is_file(), "executable required");
    let mut filter = tempfile::NamedTempFile::new()?;
    filter.write_all(&socket_policy())?;
    filter.flush()?;
    let mut c = Command::new("/usr/bin/bwrap");
    c.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args([
            "--new-session",
            "--die-with-parent",
            "--unshare-pid",
            "--unshare-ipc",
            "--unshare-uts",
            "--cap-drop",
            "ALL",
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib64",
            "/lib64",
            "--symlink",
            "usr/bin",
            "/bin",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--chdir",
            "/tmp",
            "--ro-bind",
        ])
        .arg(path)
        .args(["/tool", "--ro-bind"])
        .arg(filter.path())
        .args([
            "/policy",
            "--",
            "/usr/bin/setpriv",
            "--no-new-privs",
            "--seccomp-filter",
            "/policy",
            "/tool",
        ])
        .args(&s.args);
    Ok((c, Some(filter)))
}
// Linux x86_64 classic BPF. Require native ABI and deny socket creation,
// connection, io_uring setup and namespace changes.
fn socket_policy() -> Vec<u8> {
    let mut b = Vec::new();
    let mut emit = |op: u16, t: u8, f: u8, k: u32| {
        b.extend(op.to_le_bytes());
        b.extend([t, f]);
        b.extend(k.to_le_bytes());
    };
    emit(0x20, 0, 0, 4);
    emit(0x15, 1, 0, 0xc000003e);
    emit(6, 0, 0, 0x80000000);
    emit(0x20, 0, 0, 0);
    emit(0x35, 0, 1, 0x40000000);
    emit(6, 0, 0, 0x50001);
    for n in [41, 42, 425, 272, 308] {
        emit(0x15, 0, 1, n);
        emit(6, 0, 0, 0x50001);
    }
    emit(6, 0, 0, 0x7fff0000);
    b
}
