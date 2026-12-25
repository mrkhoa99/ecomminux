//! Modules use the framework, and the framework never uses a module.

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
