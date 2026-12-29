//! Modules use the framework, and the framework never uses a module.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

#[test]
fn the_framework_uses_no_module() {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--offline", "--format-version=1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(output.status.success());
    let project: Value = serde_json::from_slice(&output.stdout).unwrap();
    let framework = format!("{}/framework/", project["workspace_root"].as_str().unwrap());
    let mut packages = 0;
    for package in project["packages"].as_array().unwrap() {
        let file = package["manifest_path"].as_str().unwrap();
        if !file.starts_with(&framework) {
            continue;
        }
        packages += 1;
        for dependency in package["dependencies"].as_array().unwrap() {
            // Only our own packages have a path.
            if let Some(path) = dependency["path"].as_str() {
                let name = &package["name"];
                assert!(path.starts_with(&framework), "{name} uses {path}");
            }
        }
    }
    assert!(packages >= 3, "found {packages} packages in {framework}");
}

/// The storage change that once made them has to stay.
const OLD: &str = "kernel/migrations/kernel/0004_audit.sql";

#[test]
fn the_framework_names_no_table_of_the_audit_record() {
    let framework = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../framework");
    let tables = [
        "kernel.audit",
        "audit_change",
        "audit.entry",
        "entry_change",
    ];
    let mut folders = vec![framework.clone()];
    let (mut files, mut found) = (0, Vec::new());
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if path
                .extension()
                .is_none_or(|end| end != "rs" && end != "sql")
            {
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            if tables.iter().any(|table| text.contains(table)) {
                found.push(path);
            }
        }
    }
    assert!(files > 100, "{files}");
    assert_eq!(found, [framework.join(OLD)]);
}
