//! Copie dans le presse-papiers : wl-copy (Wayland), xclip / xsel (X11),
//! et toujours la séquence OSC 52, comprise par la plupart des terminaux
//! (y compris via SSH ou tmux avec `set -g set-clipboard on`).

use std::io::Write;
use std::process::{Command, Stdio};

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn pipe_to(cmd: &str, args: &[&str], text: &str) -> bool {
    let Ok(mut child) = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(text.as_bytes()).is_err() {
            return false;
        }
    }
    // wl-copy / xclip restent en arrière-plan pour servir la sélection :
    // on n'attend que la fin de l'écriture, pas celle du processus.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    true
}

/// Copie `text` ; renvoie le moyen utilisé (pour l'afficher).
pub fn copy(text: &str) -> &'static str {
    // OSC 52 : envoyé directement au terminal.
    let osc = format!("\x1b]52;c;{}\x07", base64(text.as_bytes()));
    let mut out = std::io::stdout();
    let _ = out.write_all(osc.as_bytes());
    let _ = out.flush();

    if std::env::var_os("WAYLAND_DISPLAY").is_some() && pipe_to("wl-copy", &[], text) {
        return "wl-copy";
    }
    if std::env::var_os("DISPLAY").is_some() {
        if pipe_to("xclip", &["-selection", "clipboard"], text) {
            return "xclip";
        }
        if pipe_to("xsel", &["--clipboard", "--input"], text) {
            return "xsel";
        }
    }
    "OSC 52"
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_rfc4648() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
    }
}
