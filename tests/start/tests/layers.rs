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

/// The framework once had these tables. The storage change that made them has to stay.
#[test]
fn the_framework_names_no_table_of_a_module() {
    let audit = [
        "kernel.audit",
        "audit_change",
        "audit.entry",
        "entry_change",
    ];
    only_in("kernel/migrations/kernel/0004_audit.sql", &audit);
    let access = [
        "kernel.caller",
        "kernel.role",
        "kernel.access_key",
        "caller_role",
        "role_permission",
        "access.caller",
        "access.role",
        "access.access_key",
    ];
    only_in("kernel/migrations/kernel/0003_access.sql", &access);
    let customer = [
        "kernel.session",
        "TABLE session",
        "customer.session",
        "customer.account",
    ];
    only_in("kernel/migrations/kernel/0012_session.sql", &customer);
}

fn only_in(old: &str, tables: &[&str]) {
    let framework = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../framework");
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
    assert_eq!(found, [framework.join(old)]);
}
