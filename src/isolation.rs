//! Fail-closed, local stdio launcher. No in-process evaluation of agent code.
use super::*;
use std::io::Write;
/// Candidate file names for a command: a name that already has an extension
/// is used as-is (CreateProcess semantics); a bare name tries each PATHEXT
/// entry in order.
fn candidates(bin: &str, exts: &[String]) -> Vec<String> {
    if Path::new(bin).extension().is_some() {
        return vec![bin.to_string()];
    }
    exts.iter().map(|e| format!("{bin}{e}")).collect()
}
/// Search `dirs` for `bin`, honoring the platform extension list. Kept pure so
/// resolution order is testable without mutating process state.
fn locate(bin: &str, dirs: &[PathBuf], exts: &[String]) -> Option<PathBuf> {
    let names = candidates(bin, exts);
    for d in dirs {
        for n in &names {
            let cand = d.join(n);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}
fn extensions() -> Vec<String> {
    if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .filter(|x| !x.is_empty())
            .map(|x| x.to_ascii_lowercase())
            .collect()
    } else {
        vec![String::new()]
    }
}
/// Resolve an upstream command the same way process startup does: explicit
/// paths are used as given (relative ones against the working directory);
/// bare names are looked up in the gateway's own directory (Windows) and
/// PATH, honoring PATHEXT. The working directory is deliberately not searched
/// for bare names, so one configuration resolves identically from every
/// directory.
pub fn resolve(bin: &str) -> Option<PathBuf> {
    let p = Path::new(bin);
    let explicit = p.is_absolute() || bin.contains('/') || (cfg!(windows) && bin.contains('\\'));
    if explicit {
        let c = if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir().ok()?.join(p)
        };
        return c.is_file().then_some(c);
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    if cfg!(windows)
        && let Ok(exe) = std::env::current_exe()
        && let Some(d) = exe.parent()
    {
        dirs.push(d.to_path_buf())
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path))
    }
    locate(bin, &dirs, &extensions())
}
/// Stable identity for a configured command. Equivalent references to the
/// same executable share identity; a different resolved executable yields a
/// different revision and invalidates grants.
pub fn identity(bin: &str) -> String {
    resolve(bin)
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| bin.to_string())
}
#[cfg(windows)]
fn shim(target: &Path) -> bool {
    target
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}
/// npm installs `npx`/`npm` as batch shims around a Node entry point. Running
/// Node directly avoids cmd.exe quoting entirely and preserves every
/// argument exactly.
#[cfg(windows)]
fn npm_entry(target: &Path) -> Option<(PathBuf, PathBuf)> {
    let stem = target.file_stem()?.to_str()?.to_ascii_lowercase();
    if stem != "npx" && stem != "npm" {
        return None;
    }
    let dir = target.parent()?;
    let js = dir
        .join("node_modules")
        .join("npm")
        .join("bin")
        .join(format!("{stem}-cli.js"));
    if !js.is_file() {
        return None;
    }
    let node = dir.join("node.exe");
    let node = if node.is_file() {
        node
    } else {
        resolve("node")?
    };
    Some((node, js))
}
/// Characters that cannot be represented safely on a cmd.exe command line.
/// `%` expands even inside quotes, `!` under delayed expansion, and the rest
/// are command separators or redirections.
#[cfg(windows)]
fn cmd_safe(s: &str) -> bool {
    !s.chars().any(|c| {
        matches!(
            c,
            '"' | '%' | '!' | '^' | '&' | '|' | '<' | '>' | '(' | ')' | '\r' | '\n' | '\0'
        )
    })
}
/// Quote one argument for an MSVCRT-style parser. Quotes inside arguments are
/// rejected beforehand; trailing backslashes are doubled so the closing quote
/// stays a delimiter.
#[cfg(windows)]
fn quote(s: &str) -> String {
    let mut q = String::with_capacity(s.len() + 3);
    q.push('"');
    q.push_str(s);
    let trailing = s.chars().rev().take_while(|c| *c == '\\').count();
    q.extend(std::iter::repeat_n('\\', trailing));
    q.push('"');
    q
}
/// Command line for `cmd.exe /d /s /c`. The extra outer quotes make cmd strip
/// exactly one pair, keeping the quoted executable path intact.
#[cfg(windows)]
fn cmd_line(target: &Path, args: &[String]) -> Result<String> {
    let t = target.to_string_lossy();
    ensure!(cmd_safe(&t), "unsupported characters in executable path");
    for a in args {
        ensure!(
            cmd_safe(a),
            "argument cannot be passed safely through cmd.exe: {a:?}"
        );
    }
    let mut line = String::from("\"");
    line.push_str(&quote(&t));
    for a in args {
        line.push(' ');
        line.push_str(&quote(a));
    }
    line.push('"');
    Ok(line)
}
/// Build a launcher with its arguments. Prefer a real executable; batch shims
/// go through cmd.exe only when no direct interpreter entry point exists.
fn launch(target: &Path, args: &[String]) -> Result<Command> {
    #[cfg(windows)]
    {
        if shim(target) {
            if let Some((node, js)) = npm_entry(target) {
                let mut c = Command::new(node);
                c.arg(js).args(args);
                return Ok(c);
            }
            let mut c =
                Command::new(std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into()));
            c.arg("/d").arg("/s").arg("/c").raw_arg(cmd_line(target, args)?);
            return Ok(c);
        }
    }
    let mut c = Command::new(target);
    c.args(args);
    Ok(c)
}
pub fn child(bin: &str, s: &Server) -> Result<(Command, Option<tempfile::NamedTempFile>)> {
    if s.trusted_local {
        let target = resolve(bin).unwrap_or_else(|| PathBuf::from(bin));
        let mut c = launch(&target, &s.args)?;
        c.env_clear();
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equivalent_paths_share_identity() {
        let exe = std::env::current_exe().unwrap();
        let direct = identity(&exe.to_string_lossy());
        let dotted = exe
            .parent()
            .unwrap()
            .join(".")
            .join(exe.file_name().unwrap());
        assert_eq!(direct, identity(&dotted.to_string_lossy()));
    }
    #[test]
    fn unresolvable_command_falls_back_to_raw() {
        assert_eq!(
            identity("mcp2api-no-such-exe-xyz"),
            "mcp2api-no-such-exe-xyz"
        );
    }
    #[test]
    fn different_executables_have_different_identity() {
        let a = identity(&std::env::current_exe().unwrap().to_string_lossy());
        let b = identity("cmd.exe");
        assert_ne!(a, b);
    }
    #[test]
    fn locate_prefers_directory_order_and_extensions() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("tool.cmd"), b"x").unwrap();
        std::fs::write(b.join("tool.exe"), b"x").unwrap();
        let exts = vec![".exe".to_string(), ".cmd".to_string()];
        // PATH order wins across directories: the first directory is searched
        // with every extension before the next directory.
        assert_eq!(
            locate("tool", &[a.clone(), b.clone()], &exts),
            Some(a.join("tool.cmd"))
        );
        // Within one directory the PATHEXT order decides.
        std::fs::write(a.join("tool.exe"), b"x").unwrap();
        assert_eq!(
            locate("tool", &[a.clone(), b.clone()], &exts),
            Some(a.join("tool.exe"))
        );
        // A name with an extension is used verbatim, without appending PATHEXT.
        assert_eq!(
            locate("tool.cmd", &[a.clone()], &exts),
            Some(a.join("tool.cmd"))
        );
        assert_eq!(locate("missing", &[a, b], &exts), None);
    }
    #[test]
    fn bare_names_resolve_from_path_not_cwd() {
        let expected = if cfg!(windows) {
            std::process::Command::new("where.exe")
                .arg("cmd.exe")
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().map(str::to_string))
                .flatten()
        } else {
            Some("/bin/sh".to_string())
        };
        if let Some(expected) = expected {
            let got = resolve(if cfg!(windows) { "cmd.exe" } else { "sh" })
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let want = std::path::Path::new(&expected)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_lowercase();
            assert!(
                got.to_lowercase().ends_with(&want),
                "resolved {got} should match {expected}"
            );
        }
    }
    #[cfg(windows)]
    #[test]
    fn npm_shims_run_node_directly() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join("node_modules/npm/bin")).unwrap();
        std::fs::write(dir.join("node.exe"), b"x").unwrap();
        std::fs::write(dir.join("npx.cmd"), b"x").unwrap();
        std::fs::write(dir.join("node_modules/npm/bin/npx-cli.js"), b"x").unwrap();
        let (node, js) = npm_entry(&dir.join("npx.cmd")).unwrap();
        assert_eq!(node, dir.join("node.exe"));
        assert_eq!(js, dir.join("node_modules/npm/bin/npx-cli.js"));
        let args = vec!["-y".to_string(), "a b&c".to_string()];
        let cmd = launch(&dir.join("npx.cmd"), &args).unwrap();
        assert_eq!(cmd.as_std().get_program(), node.as_os_str());
        let got: Vec<_> = cmd.as_std().get_args().collect();
        assert_eq!(got, [js.as_os_str(), "-y".as_ref(), "a b&c".as_ref()]);
    }
    #[cfg(windows)]
    #[test]
    fn cmd_line_quotes_target_and_arguments() {
        let target = Path::new(r"C:\Program Files\nodejs\custom.cmd");
        let args = vec![
            "-y".to_string(),
            "@scope/pkg".to_string(),
            "two words".to_string(),
            "trailing\\".to_string(),
        ];
        let line = cmd_line(target, &args).unwrap();
        assert_eq!(
            line,
            "\"\"C:\\Program Files\\nodejs\\custom.cmd\" \"-y\" \"@scope/pkg\" \"two words\" \"trailing\\\\\"\""
        );
    }
    #[cfg(windows)]
    #[test]
    fn cmd_line_rejects_metacharacters() {
        let target = Path::new(r"C:\tools\run.cmd");
        for bad in ["a&b", "a|b", "a%b%", "a\"b", "a>b", "a^b", "a(b)"] {
            assert!(
                cmd_line(target, &[bad.to_string()]).is_err(),
                "{bad} must be rejected"
            );
        }
        assert!(cmd_line(Path::new(r"C:\tools\100%\run.cmd"), &[]).is_err());
    }
}
