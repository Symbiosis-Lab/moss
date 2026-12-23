//! The two scanning primitives every source-scan invariant test shares: which
//! lines sit inside a `#[cfg(test)]` item, and a walk over a tree's `.rs` files.
//! Each consumer owns its own patterns, exemptions and message.

use std::fs;
use std::path::Path;

/// Line numbers (0-indexed) that sit inside a `#[cfg(test)]` item.
pub fn cfg_test_lines(lines: &[&str]) -> Vec<bool> {
    let code = blank_non_code(&lines.join("\n"));
    let lines: Vec<&str> = code.split('\n').collect();
    let mut skipped = vec![false; lines.len()];
    let mut idx = 0;
    while idx < lines.len() {
        if !lines[idx].trim_start().starts_with("#[cfg(test)]") {
            idx += 1;
            continue;
        }
        let mut depth = 0usize;
        let mut opened = false;
        let mut j = idx;
        while j < lines.len() {
            skipped[j] = true;
            let mut ended = false;
            for ch in lines[j].chars() {
                match ch {
                    '{' => {
                        depth += 1;
                        opened = true;
                    }
                    '}' => depth = depth.saturating_sub(1),
                    ';' if !opened => ended = true,
                    _ => {}
                }
            }
            if ended || (opened && depth == 0) {
                break;
            }
            j += 1;
        }
        idx = j + 1;
    }
    skipped
}

/// Walks a directory, or visits a single `.rs` file.
pub fn walk_rust_files(dir: &Path, visit: &mut dyn FnMut(&Path)) {
    if dir.is_file() {
        visit(dir);
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "target" || name.starts_with('.') {
                continue;
            }
            walk_rust_files(&path, visit);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            visit(&path);
        }
    }
}

/// `src` with every comment, string and char literal blanked to spaces, lines
/// and byte offsets kept, so a brace in one is not read as code.
pub fn blank_non_code(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let mut i = 0usize;
    let blank = |out: &mut Vec<u8>, from: usize, to: usize| {
        for k in from..to.min(out.len()) {
            if out[k] != b'\n' {
                out[k] = b' ';
            }
        }
    };
    while i < b.len() {
        match b[i] {
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                let end = b[i..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .map_or(b.len(), |p| i + p);
                blank(&mut out, i, end);
                i = end;
            }
            b'/' if i + 1 < b.len() && b[i + 1] == b'*' => {
                let start = i;
                let mut depth = 1usize;
                i += 2;
                while i < b.len() && depth > 0 {
                    if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if b[i] == b'*' && i + 1 < b.len() && b[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                blank(&mut out, start, i);
            }
            b'r' | b'b' if !(i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_')) => {
                let mut j = i;
                if b[j] == b'b' {
                    j += 1;
                    if j >= b.len() || b[j] != b'r' {
                        i += 1;
                        continue;
                    }
                }
                j += 1;
                let hash_start = j;
                while j < b.len() && b[j] == b'#' {
                    j += 1;
                }
                if j >= b.len() || b[j] != b'"' {
                    i += 1;
                    continue;
                }
                let hashes = j - hash_start;
                let start = i;
                j += 1;
                while j < b.len() {
                    if b[j] == b'"'
                        && b[j + 1..]
                            .iter()
                            .take(hashes)
                            .filter(|&&c| c == b'#')
                            .count()
                            == hashes
                    {
                        j += 1 + hashes;
                        break;
                    }
                    j += 1;
                }
                blank(&mut out, start, j);
                i = j;
            }
            b'"' => {
                let start = i;
                i += 1;
                while i < b.len() {
                    match b[i] {
                        b'\\' => i += 2,
                        b'"' => {
                            i += 1;
                            break;
                        }
                        _ => i += 1,
                    }
                }
                blank(&mut out, start, i);
            }
            b'\'' => {
                let is_escape = i + 1 < b.len() && b[i + 1] == b'\\';
                let is_simple = i + 2 < b.len() && b[i + 2] == b'\'';
                if is_escape || is_simple {
                    let start = i;
                    i += 1;
                    while i < b.len() {
                        match b[i] {
                            b'\\' => i += 2,
                            b'\'' => {
                                i += 1;
                                break;
                            }
                            _ => i += 1,
                        }
                    }
                    blank(&mut out, start, i);
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    String::from_utf8(out).expect("blanking only replaces whole tokens with ASCII spaces")
}

#[test]
fn a_brace_in_a_string_does_not_end_the_test_module() {
    let src = r#"
/// Runs under `#[cfg(test)]`.
fn shipped() {}
#[cfg(test)]
mod tests {
    const CLOSE: &str = " }";
    fn covered() {}
}
fn after() {}"#;
    let lines: Vec<&str> = src.lines().collect();
    let skipped = cfg_test_lines(&lines);
    let covered = |name: &str| skipped[lines.iter().position(|l| l.contains(name)).unwrap()];
    assert!(covered("fn covered"));
    assert!(!covered("fn shipped") && !covered("fn after"));
}
