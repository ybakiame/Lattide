use std::{env, path::PathBuf, process::Command};

pub fn main() {
    const ICON: &str = "../../assets/brand/lattide.ico";
    println!("cargo:rerun-if-changed={ICON}");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let rc = out.join("lattide.rc");
    let res = out.join("lattide.res");
    // NSH uses icon group 1 for the window class and Alt+Tab.
    std::fs::write(&rc, format!("1 ICON \"{ICON}\"\n")).unwrap();
    #[cfg(windows)]
    let mut compiler = find_msvc_tools::find(&env::var("TARGET").unwrap(), "rc.exe")
        .unwrap_or_else(|| Command::new("rc.exe"));
    #[cfg(not(windows))]
    let mut compiler = Command::new("llvm-rc");
    let status = compiler
        .arg("/fo")
        .arg(&res)
        .arg(rc)
        .status()
        .expect("run Windows resource compiler");
    assert!(status.success(), "failed to embed Lattide icon");
    // Do not propagate a second icon through the extension library into Settings.
    println!("cargo:rustc-link-arg-bins={}", res.display());
}
