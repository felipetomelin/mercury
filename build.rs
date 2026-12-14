use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=MERCURY_BUILD_CHANNEL");
    println!("cargo:rerun-if-env-changed=MERCURY_BUILD_ID");
    println!("cargo:rerun-if-env-changed=MERCURY_BUILD_COMMIT");

    // This script runs on the host; the adapter follows the Cargo target.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        build_macos_capture();
    }
}

fn build_macos_capture() {
    const SOURCE: &str = "src/voice/macos_capture.m";
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-changed=src/voice/macos_capture.h");
    for key in ["DEVELOPER_DIR", "SDKROOT", "MACOSX_DEPLOYMENT_TARGET"] {
        println!("cargo:rerun-if-env-changed={key}");
    }

    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        other => panic!("unsupported macOS capture architecture: {other:?}"),
    };
    // Match rustc's target baseline, including its handling of user overrides.
    let deployment = Command::new(env::var_os("RUSTC").expect("RUSTC"))
        .args(["--print", "deployment-target", "--target"])
        .arg(env::var_os("TARGET").expect("TARGET"))
        .output()
        .expect("query rustc deployment target");
    assert!(
        deployment.status.success(),
        "cannot query rustc deployment target: {}",
        String::from_utf8_lossy(&deployment.stderr)
    );
    let deployment = std::str::from_utf8(&deployment.stdout)
        .expect("UTF-8 deployment target")
        .trim()
        .strip_prefix("MACOSX_DEPLOYMENT_TARGET=")
        .expect("macOS deployment target");

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let object = out.join("macos_capture.o");
    let archive = out.join("libmercury_macos_capture.a");
    run(Command::new("xcrun")
        .args(["--sdk", "macosx", "clang", "-arch", arch])
        .arg(format!("-mmacosx-version-min={deployment}"))
        .args([
            "-fobjc-arc",
            "-fobjc-arc-exceptions",
            "-Werror=unguarded-availability",
            "-c",
            SOURCE,
            "-o",
        ])
        .arg(&object));
    run(Command::new("xcrun")
        .args(["--sdk", "macosx", "ar", "crs"])
        .arg(archive)
        .arg(object));

    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=mercury_macos_capture");
    println!("cargo:rustc-link-lib=framework=AVFoundation");
    println!("cargo:rustc-link-lib=framework=Foundation");
}

fn run(command: &mut Command) {
    let status = command
        .status()
        .unwrap_or_else(|err| panic!("cannot run {command:?}: {err}"));
    assert!(status.success(), "{command:?} failed: {status}");
}
