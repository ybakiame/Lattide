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
    let name = env!("CARGO_PKG_NAME");
    let description = match name {
        "lattide" => "Lattide Window Manager",
        "lattidectl" => "Lattide Control Client",
        "lattide-settings" => "Lattide Settings",
        "lattide-ext" => "Lattide Extension Tools",
        "lattide-tsx" => "Lattide TSX Host",
        _ => panic!("missing Windows file description for {name}"),
    };
    let version = env!("CARGO_PKG_VERSION");
    let numeric = concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ",",
        env!("CARGO_PKG_VERSION_MINOR"),
        ",",
        env!("CARGO_PKG_VERSION_PATCH"),
        ",0"
    );
    let flags = if env!("CARGO_PKG_VERSION_PRE").is_empty() {
        0
    } else {
        2
    };
    // NSH looks up icon group 1 for the window class and Alt+Tab.
    let resources = format!(
        r#"1 ICON "{ICON}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEFLAGSMASK 0x3f
FILEFLAGS {flags}
FILEOS 0x40004
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "FileDescription", "{description}\0"
            VALUE "FileVersion", "{version}\0"
            VALUE "InternalName", "{name}\0"
            VALUE "OriginalFilename", "{name}.exe\0"
            VALUE "ProductName", "Lattide\0"
            VALUE "ProductVersion", "{version}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    );
    std::fs::write(&rc, resources).unwrap();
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
    assert!(status.success(), "failed to embed Windows resources");
    // Do not propagate duplicate resources through the extension library into Settings.
    println!("cargo:rustc-link-arg-bins={}", res.display());
}
