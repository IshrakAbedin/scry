//! A tiny virtual terminal for rich-renderer tests: understands text, `\n`, `\r`,
//! cursor-up (`ESC [ n A`), clear-to-end-of-screen (`ESC [ J`), and drops colour codes
//! (`ESC [ ... m`). Returns what would be visible.
#![allow(dead_code)]

pub fn screen(bytes: &[u8]) -> String {
    let text = String::from_utf8(bytes.to_vec()).expect("utf-8");
    let mut lines: Vec<String> = vec![String::new()];
    let mut row = 0usize;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => {
                row += 1;
                if row == lines.len() {
                    lines.push(String::new());
                }
            }
            '\r' => {}
            '\u{1b}' => {
                assert_eq!(chars.next(), Some('['), "only CSI sequences");
                let mut param = String::new();
                let cmd = loop {
                    let c = chars.next().expect("complete escape sequence");
                    if c.is_ascii_digit() || c == ';' {
                        param.push(c);
                    } else {
                        break c;
                    }
                };
                match cmd {
                    'A' => row = row.saturating_sub(param.parse::<usize>().unwrap_or(1)),
                    'J' => {
                        lines.truncate(row + 1);
                        lines[row].clear();
                    }
                    'm' => {}
                    other => panic!("unexpected escape {other}"),
                }
            }
            c => lines[row].push(c),
        }
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

/// Whether any colour (SGR) code was written.
pub fn has_color(bytes: &[u8]) -> bool {
    String::from_utf8_lossy(bytes).contains("m") && bytes.windows(2).any(|w| w == b"\x1b[") && {
        let s = String::from_utf8_lossy(bytes);
        s.split("\u{1b}[").skip(1).any(|part| {
            part.split_once('m')
                .is_some_and(|(p, _)| p.chars().all(|c| c.is_ascii_digit() || c == ';'))
        })
    }
}
