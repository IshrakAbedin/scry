//! `#[path]` module attributes must resolve on every platform (regression: Linux and macOS CI
//! failed on a path that only Windows could resolve). On POSIX, every `..` is resolved on
//! disk, so each folder along the way must exist. Inside an inline module, `#[path]` starts
//! from a folder named after that module, which usually does not exist, so only file-scope
//! (unindented) `#[path]` attributes are allowed.

mod common;

use std::path::{Component, Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Resolve `rel` from `base` one component at a time, requiring every step to exist.
fn resolves_posix_style(base: &Path, rel: &str) -> bool {
    let mut current = base.to_path_buf();
    for component in Path::new(rel).components() {
        match component {
            Component::ParentDir => {
                if !current.is_dir() {
                    return false;
                }
                current.pop();
            }
            Component::Normal(part) => current.push(part),
            _ => return false,
        }
        if !current.exists() {
            return false;
        }
    }
    current.is_file()
}

#[test]
fn path_attributes_are_file_scope_and_resolve_on_posix() {
    let root = common::repo_path(&[]);
    let mut files = vec![root.join("build.rs")];
    rust_files(&root.join("src"), &mut files);
    rust_files(&root.join("tests"), &mut files);
    let mut checked = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for line in text.lines() {
            let trimmed = line.trim_start();
            let Some(rest) = trimmed.strip_prefix("#[path = \"") else {
                continue;
            };
            let rel = rest.split('"').next().unwrap();
            assert_eq!(
                trimmed.len(),
                line.len(),
                "{}: `#[path]` inside an inline module: {line}",
                file.display()
            );
            let base = file.parent().unwrap();
            assert!(
                resolves_posix_style(base, rel),
                "{}: `{rel}` does not resolve from {}",
                file.display(),
                base.display()
            );
            checked += 1;
        }
    }
    assert!(
        checked >= 2,
        "found the build.rs and pdfium.rs attributes ({checked})"
    );
}
