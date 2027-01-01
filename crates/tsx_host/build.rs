#[path = "../../tools/windows-resources.rs"]
mod resources;

fn main() {
    resources::main();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let classes = serde_json::to_string(&*lattide_widget_classes::CLASSES).unwrap();
    std::fs::write(
        out.join("classes.js"),
        format!("const utilities = {classes};\n"),
    )
    .unwrap();
}
