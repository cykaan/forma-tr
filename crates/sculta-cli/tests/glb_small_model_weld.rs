//! A part modelled in millimetres is written to GLB in meters, 1000x smaller. Reading it back
//! must not weld distinct corners of fine detail together.

use std::process::Command;

#[test]
fn millimetre_text_survives_a_glb_round_trip() {
    let bin = env!("CARGO_BIN_EXE_forma");
    let dir = std::env::temp_dir().join(format!("forma_glb_weld_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let script = dir.join("label.forma");
    let glb = dir.join("label.glb");
    // 1 mm lettering, as embossed on small printed parts.
    std::fs::write(&script, "a = text3d(\"AB\", size=1)\n").expect("write script");
    let out = Command::new(bin)
        .args(["eval", "--unit", "mm", "-o"])
        .arg(&glb)
        .arg(&script)
        .output()
        .expect("run forma eval");
    assert!(out.status.success(), "eval failed: {}", String::from_utf8_lossy(&out.stderr));
    let out = Command::new(bin)
        .args(["inspect", "--unit", "mm", "--json"])
        .arg(&glb)
        .output()
        .expect("run forma inspect");
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains("\"watertight\":true"), "{json}");
    std::fs::remove_dir_all(&dir).ok();
}
