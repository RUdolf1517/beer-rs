use std::process::Command;

#[test]
fn version_flag_reports_the_package_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_beer"))
        .arg("--version")
        .output()
        .unwrap();

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim_end(),
        format!("beer-rs {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn version_flag_has_a_short_alias() {
    let output = Command::new(env!("CARGO_BIN_EXE_beer"))
        .arg("-V")
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("beer-rs "));
}
