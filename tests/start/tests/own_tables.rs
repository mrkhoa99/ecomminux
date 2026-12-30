//! A module reads and writes only its own tables (principle II of the constitution).

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::fs;
use std::path::{Path, PathBuf};

fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|end| end == "rs") {
            found.push(path);
        }
    }
}

/// The schema of each table in SQL, such as `sales` in `FROM sales.line`.
fn schemas(code: &str) -> Vec<&str> {
    let words: Vec<_> = code.split_whitespace().collect();
    let pairs = words.windows(2);
    let tables = pairs.filter(|pair| {
        let word = pair[0].trim_start_matches(['(', '"']);
        ["FROM", "JOIN", "INTO", "UPDATE"].contains(&word)
    });
    tables
        .filter_map(|pair| Some(pair[1].split_once('.')?.0))
        .collect()
}

#[test]
fn a_module_uses_only_its_own_tables() {
    let modules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modules");
    let names = fs::read_dir(&modules).unwrap().map(|entry| {
        let name = entry.unwrap().file_name();
        name.into_string().unwrap()
    });
    let mut names: Vec<_> = names.collect();
    names.push("kernel".to_owned());
    let (mut seen, mut wrong) = (0, Vec::new());
    for own in &names {
        let folder = modules.join(own).join("src");
        let mut files = Vec::new();
        if folder.is_dir() {
            rust_files(&folder, &mut files);
        }
        for file in files {
            let code = fs::read_to_string(&file).unwrap();
            for schema in schemas(&code) {
                if schema == own {
                    seen += 1;
                } else if names.iter().any(|name| name == schema) {
                    wrong.push(format!("{} uses a table of {schema}", file.display()));
                }
            }
        }
    }
    assert!(seen > 100, "only {seen} tables were found");
    assert!(wrong.is_empty(), "{wrong:#?}");
}
