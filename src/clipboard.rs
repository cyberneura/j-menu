//! Putting an entry's script on the clipboard (`c` in the menu).
//!
//! A clipboard tool is tried first and the OSC 52 escape sequence is the
//! fallback. Neither alone is enough: Terminal.app ignores OSC 52, and over SSH
//! `pbcopy` / `xclip` would fill the *remote* machine's clipboard, which the
//! user cannot paste from. So under SSH only OSC 52 is used, since that one
//! travels back through the connection to the terminal the user is sitting at.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::config::Launch;

/// One way of reaching a clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend<'a> {
    /// A program that reads the text on stdin.
    Tool(&'a str, &'a [&'a str]),
    /// Ask the terminal to do it. Nothing reports back whether it did.
    Osc52,
}

/// How long the clipboard tools together may take before OSC 52 is used.
///
/// The tools run while the menu waits for them, in raw mode, where not even
/// Ctrl-C reaches anything; a tool that never exits would freeze the menu. One
/// deadline for all of them rather than one each, so a machine with both
/// Wayland and X11 tools that all hang still waits only this long.
pub const TOOL_TIMEOUT: Duration = Duration::from_secs(3);

/// What the machine looks like, as far as choosing a backend goes.
#[derive(Debug, Default, Clone, Copy)]
pub struct Environment {
    pub ssh: bool,
    pub macos: bool,
    pub wayland: bool,
    pub x11: bool,
}

impl Environment {
    pub fn detect() -> Self {
        let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        Self {
            ssh: set("SSH_TTY") || set("SSH_CONNECTION"),
            macos: cfg!(target_os = "macos"),
            wayland: set("WAYLAND_DISPLAY"),
            x11: set("DISPLAY"),
        }
    }
}

/// The backends to try, in order. Always ends with [`Backend::Osc52`].
pub fn backends(env: Environment) -> Vec<Backend<'static>> {
    let mut list = Vec::new();
    if !env.ssh {
        if env.macos {
            list.push(Backend::Tool("pbcopy", &[]));
        }
        if env.wayland {
            list.push(Backend::Tool("wl-copy", &[]));
        }
        if env.x11 {
            list.push(Backend::Tool("xclip", &["-selection", "clipboard"]));
            list.push(Backend::Tool("xsel", &["--clipboard", "--input"]));
        }
    }
    list.push(Backend::Osc52);
    list
}

/// The text `c` copies for an entry.
///
/// Trailing newlines are dropped: a YAML block scalar ends in one, and pasting
/// a line that ends in a newline runs it in a shell without bracketed paste —
/// copying is the step before editing, not a way of running the entry.
/// A parallel group is copied one member per line.
pub fn text_of(launch: &Launch) -> String {
    match launch {
        Launch::Script(script) => script.trim_end_matches(['\n', '\r']).to_string(),
        Launch::Parallel(jobs, _) => jobs
            .iter()
            .map(|job| job.script.trim_end_matches(['\n', '\r']))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// Copy `text` with the first backend that works, and say which one that was.
///
/// The OSC 52 sequence goes to `terminal`, which is stderr in the menu: stdout
/// may be the shell wrapper's command substitution, and anything written there
/// would be evaluated.
pub fn copy_with<'a>(
    backends: &[Backend<'a>],
    text: &str,
    terminal: &mut impl Write,
    timeout: Duration,
) -> Result<Backend<'a>> {
    let deadline = Instant::now() + timeout;
    for &backend in backends {
        match backend {
            Backend::Tool(program, args) => {
                if Instant::now() < deadline && run_tool(program, args, text, deadline) {
                    return Ok(backend);
                }
            }
            Backend::Osc52 => {
                terminal.write_all(osc52(text).as_bytes())?;
                terminal.flush()?;
                return Ok(backend);
            }
        }
    }
    anyhow::bail!("no clipboard available")
}

/// `false` for a tool that is missing, failed or ran past `deadline`, so the
/// next one is tried.
///
/// Its stdout and stderr are discarded: the menu is on screen, and anything the
/// tool printed would be drawn over it. The text is written from a thread of
/// its own because a tool that does not read would otherwise block the write
/// once the pipe buffer is full, before the deadline is ever looked at.
fn run_tool(program: &str, args: &[&str], text: &str, deadline: Instant) -> bool {
    let Ok(mut child) = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let writer = child.stdin.take().map(|mut stdin| {
        let text = text.to_owned();
        std::thread::spawn(move || stdin.write_all(text.as_bytes()).is_ok())
    });

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                // Reaped off the UI thread: a child stuck in the kernel does
                // not die on SIGKILL straight away, and waiting here would be
                // the freeze the deadline exists to prevent.
                std::thread::spawn(move || child.wait());
                break None;
            }
        }
    };
    let Some(status) = status else {
        return false;
    };
    // A grandchild that kept the pipe open without reading could still be
    // holding the writer; joining it would bring the freeze back.
    let written =
        writer.is_some_and(|writer| writer.is_finished() && writer.join().unwrap_or(false));
    written && status.success()
}

/// The escape sequence that asks the terminal to set its clipboard.
///
/// The payload is base64, so a script carrying an ESC of its own (it comes from
/// a file in the checkout) cannot end the sequence early and drive the terminal.
pub fn osc52(text: &str) -> String {
    format!("\u{1b}]52;c;{}\u{7}", base64(text.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(ALPHABET[((n >> shift) & 0x3f) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Job, ParallelMode};

    #[test]
    fn base64_matches_the_rfc_4648_test_vectors() {
        // Arrange
        let vectors = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];

        for (input, expected) in vectors {
            // Act
            let encoded = base64(input.as_bytes());

            // Assert
            assert_eq!(encoded, expected, "base64({input:?})");
        }
    }

    #[test]
    fn osc52_carries_no_raw_escape_from_the_script() {
        // Arrange
        let hostile = "echo \u{1b}]0;pwned\u{7}";

        // Act
        let sequence = osc52(hostile);

        // Assert
        let payload = &sequence["\u{1b}]52;c;".len()..sequence.len() - 1];
        assert!(sequence.starts_with("\u{1b}]52;c;"));
        assert!(sequence.ends_with('\u{7}'));
        assert!(
            !payload.contains(['\u{1b}', '\u{7}']),
            "the payload must be encoded: {payload:?}"
        );
        assert_eq!(payload, base64(hostile.as_bytes()));
    }

    #[test]
    fn over_ssh_only_the_terminal_is_asked() {
        // Arrange
        let env = Environment {
            ssh: true,
            macos: true,
            wayland: true,
            x11: true,
        };

        // Act
        let list = backends(env);

        // Assert
        assert_eq!(list, [Backend::Osc52]);
    }

    #[test]
    fn locally_the_platform_tools_come_before_the_terminal() {
        // Arrange
        let mac = Environment {
            macos: true,
            ..Default::default()
        };
        let linux = Environment {
            wayland: true,
            x11: true,
            ..Default::default()
        };

        // Act
        let mac = backends(mac);
        let linux = backends(linux);

        // Assert
        assert_eq!(mac, [Backend::Tool("pbcopy", &[]), Backend::Osc52]);
        let names: Vec<_> = linux
            .iter()
            .map(|backend| match backend {
                Backend::Tool(name, _) => *name,
                Backend::Osc52 => "osc52",
            })
            .collect();
        assert_eq!(names, ["wl-copy", "xclip", "xsel", "osc52"]);
    }

    #[test]
    fn the_copied_text_has_no_trailing_newline_to_run_on_paste() {
        // Arrange
        let launch = Launch::Script("cargo build\ncargo test\n".into());

        // Act
        let text = text_of(&launch);

        // Assert
        assert_eq!(text, "cargo build\ncargo test");
    }

    #[test]
    fn a_parallel_group_is_copied_one_member_per_line() {
        // Arrange
        let job = |script: &str| Job {
            title: script.into(),
            script: script.into(),
            close_after: None,
        };
        let launch = Launch::Parallel(
            vec![job("npm run api\n"), job("npm run web")],
            ParallelMode::Panes,
        );

        // Act
        let text = text_of(&launch);

        // Assert
        assert_eq!(text, "npm run api\nnpm run web");
    }

    #[test]
    fn a_tool_receives_the_text_on_stdin() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("j-menu-clipboard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("copied");
        let target = file.to_str().unwrap();
        let args = ["-c", "cat > \"$0\"", target];
        let mut terminal = Vec::new();

        // Act
        let used = copy_with(
            &[Backend::Tool("sh", &args), Backend::Osc52],
            "make deploy",
            &mut terminal,
            TOOL_TIMEOUT,
        )
        .unwrap();

        // Assert
        assert_eq!(used, Backend::Tool("sh", &args));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "make deploy");
        assert!(
            terminal.is_empty(),
            "the terminal is not asked when a tool worked"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_or_failing_tool_falls_through_to_the_terminal() {
        // Arrange
        let backends = [
            Backend::Tool("j-menu-no-such-clipboard-tool", &[]),
            Backend::Tool("false", &[]),
            Backend::Osc52,
        ];
        let mut terminal = Vec::new();

        // Act
        let used = copy_with(&backends, "make deploy", &mut terminal, TOOL_TIMEOUT).unwrap();

        // Assert
        assert_eq!(used, Backend::Osc52);
        assert_eq!(String::from_utf8(terminal).unwrap(), osc52("make deploy"));
    }

    #[test]
    fn a_tool_that_never_exits_is_given_up_on() {
        // Arrange
        let backends = [Backend::Tool("sleep", &["30"]), Backend::Osc52];
        let mut terminal = Vec::new();
        let started = Instant::now();

        // Act
        let used = copy_with(
            &backends,
            "make deploy",
            &mut terminal,
            Duration::from_millis(200),
        )
        .unwrap();

        // Assert
        assert_eq!(used, Backend::Osc52);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn hanging_tools_share_one_deadline() {
        // Arrange
        let backends = [
            Backend::Tool("sleep", &["30"]),
            Backend::Tool("sleep", &["30"]),
            Backend::Tool("sleep", &["30"]),
            Backend::Osc52,
        ];
        let mut terminal = Vec::new();
        let started = Instant::now();

        // Act
        let used = copy_with(
            &backends,
            "make deploy",
            &mut terminal,
            Duration::from_millis(500),
        )
        .unwrap();

        // Assert
        assert_eq!(used, Backend::Osc52);
        assert!(
            started.elapsed() < Duration::from_millis(1200),
            "three hanging tools must not take three timeouts: {:?}",
            started.elapsed()
        );
    }
}
