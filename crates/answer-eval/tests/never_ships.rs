//! This crate must never be part of the app.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

const NAME: &str = "nearfold-answer-eval";

/// Asks Cargo what every crate of the workspace depends on. This reads the manifests and builds nothing.
#[test]
fn no_crate_uses_this_one_outside_its_tests() {
    let output = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--format-version=1",
            "--no-deps",
            "--offline",
            "--manifest-path",
        ])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .output()
        .unwrap();
    assert!(output.status.success(), "cargo metadata failed");
    let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = metadata["packages"].as_array().unwrap();
    assert!(packages.iter().any(|package| package["name"] == NAME));
    assert!(
        packages.iter().any(|package| package["name"] == "nearfold"),
        "the app is not in the list"
    );

    let users: Vec<&Value> = packages
        .iter()
        .filter(|package| ships_with(package))
        .collect();
    assert!(
        users.is_empty(),
        "{NAME} is for tests only. Use it under [dev-dependencies]"
    );
}

/// Cargo gives the kind `null` for a normal dependency, and else `dev` or `build`.
fn ships_with(package: &Value) -> bool {
    let dependencies = package["dependencies"].as_array().unwrap();
    dependencies
        .iter()
        .any(|dependency| dependency["name"] == NAME && dependency["kind"] != "dev")
}

#[test]
fn the_check_sees_a_dependency_that_ships() {
    let package =
        |kind: Value| serde_json::json!({ "dependencies": [{ "name": NAME, "kind": kind }] });
    assert!(ships_with(&package(Value::Null)));
    assert!(ships_with(&package("build".into())));
    assert!(!ships_with(&package("dev".into())));
}

#[test]
fn the_installer_does_not_pack_the_test_files() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri");
    let mut read = 0;
    for entry in app.read_dir().unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json" || extension == "toml")
        {
            assert!(
                !std::fs::read_to_string(path)
                    .unwrap()
                    .contains("answer-eval")
            );
            read += 1;
        }
    }
    assert!(read >= 2, "the app's settings were not found");
}
