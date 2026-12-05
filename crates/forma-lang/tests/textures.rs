//! Forma-TR: base-color textures via `mat(..., texture="img.png", texture_scale=)`, embedded in GLB.

use forma_core::export::{write_glb_bytes, write_scene_glb_bytes};
use forma_core::Scene;
use forma_lang::{eval_script, Dialect};

/// Smallest valid-looking PNG/JPEG headers are enough: Forma embeds bytes as-is.
fn png() -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    b.extend_from_slice(&[0u8; 24]);
    b
}

fn glb_json(glb: &[u8]) -> serde_json::Value {
    let len = u32::from_le_bytes(glb[12..16].try_into().expect("GLB header")) as usize;
    serde_json::from_slice(&glb[20..20 + len]).expect("GLB JSON chunk")
}

fn scene_with_assets() -> Scene {
    let mut s = Scene::new();
    s.strict_manifold = true;
    s.insert_asset("tugla.png", png());
    s.insert_asset("tas.jpg", vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4]);
    s.insert_asset("bad.png", b"not an image".to_vec());
    s
}

#[test]
fn texture_is_embedded_in_glb_with_uvs() {
    let mut s = scene_with_assets();
    eval_script(&mut s, Dialect::Pipe, r#"w = box(4, 0.4, 2) | mat("tugla", texture="tugla.png", texture_scale=2)"#).unwrap();
    let m = s.get_part("w").unwrap();
    let t = m.materials[0].texture.as_ref().expect("texture stored");
    assert_eq!(t.mime, "image/png");
    assert_eq!(m.materials[0].color, [1.0, 1.0, 1.0, 1.0], "textured material defaults to white");

    let glb = write_glb_bytes(m, true).unwrap();
    let j = glb_json(&glb);
    assert_eq!(j["images"][0]["mimeType"], "image/png");
    assert_eq!(j["textures"][0]["source"], 0);
    let pbr = &j["materials"][0]["pbrMetallicRoughness"];
    assert_eq!(pbr["baseColorTexture"]["index"], 0);
    assert_eq!(pbr["baseColorTexture"]["extensions"]["KHR_texture_transform"]["scale"][0], 2.0);
    assert!(j["extensionsUsed"].as_array().unwrap().iter().any(|e| e == "KHR_texture_transform"));
    assert!(j["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"].is_number(), "textured faces get UVs");
    // Image bytes sit inside the BIN chunk at the declared bufferView.
    let bv = &j["bufferViews"][j["images"][0]["bufferView"].as_u64().unwrap() as usize];
    let json_len = u32::from_le_bytes(glb[12..16].try_into().expect("GLB header")) as usize;
    let bin = &glb[20 + json_len + 8..];
    let off = bv["byteOffset"].as_u64().unwrap() as usize;
    assert_eq!(&bin[off..off + png().len()], png().as_slice());
}

#[test]
fn scene_export_shares_one_image_per_texture() {
    let mut s = scene_with_assets();
    eval_script(
        &mut s,
        Dialect::Pipe,
        r#"
a = box(1,1,1) | mat("tugla", texture="tugla.png")
b = box(1,1,1, at=(3,0,0)) | mat("tugla2", texture="tugla.png", color=(1,0.8,0.8))
c = box(1,1,1, at=(6,0,0)) | mat("tas", texture="tas.jpg")
d = box(1,1,1, at=(9,0,0)) | mat("duz", color=(0.2,0.4,0.6))
"#,
    )
    .unwrap();
    let parts: Vec<(String, std::sync::Arc<forma_core::PolyMesh>)> =
        ["a", "b", "c", "d"].iter().map(|n| (n.to_string(), std::sync::Arc::clone(s.get_part(n).unwrap()))).collect();
    let refs: Vec<(&str, &std::sync::Arc<forma_core::PolyMesh>, [f64; 3])> =
        parts.iter().map(|(n, m)| (n.as_str(), m, [0.0, 0.0, 0.0])).collect();
    let glb = write_scene_glb_bytes(&refs, true).unwrap();
    let j = glb_json(&glb);
    assert_eq!(j["images"].as_array().unwrap().len(), 2, "same image file embedded once");
    assert_eq!(j["images"][1]["mimeType"], "image/jpeg");
    let with_tex = j["materials"].as_array().unwrap().iter().filter(|m| m["pbrMetallicRoughness"]["baseColorTexture"].is_object()).count();
    assert_eq!(with_tex, 3);
}

#[test]
fn texture_errors_are_named() {
    let err = |src: &str| {
        let mut s = scene_with_assets();
        eval_script(&mut s, Dialect::Pipe, src).unwrap_err()
    };
    assert!(err(r#"w = box(1,1,1) | mat("x", texture="bad.png")"#).contains("not a PNG or JPEG"));
    assert!(err(r#"w = box(1,1,1) | mat("x", texture="tugla.png", texture_scale=0)"#).contains("scale must be positive"));
    assert!(err(r#"w = box(1,1,1) | mat("x", texture_scale=2)"#).contains("texture_scale needs texture"));
    let mut s = Scene::new();
    s.allow_fs_import = false;
    let e = eval_script(&mut s, Dialect::Pipe, r#"w = box(1,1,1) | mat("x", texture="secret.png")"#).unwrap_err();
    assert!(e.contains("sandboxed"), "{e}");
}

#[test]
fn issue_173_vertical_bevel_keeps_per_face_materials() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, r#"a = box(2,2,1) | mat("kirmizi", color=(1,0,0), faces="top") | bevel(vertical, 0.1)"#).unwrap();
    let m = s.get_part("a").unwrap();
    assert_eq!(m.materials.len(), 2, "both materials kept");
    let red = m.materials.iter().position(|x| x.color[0] > 0.99 && x.color[1] < 0.01).expect("red material") as u16;
    for (fi, f) in m.faces.iter().enumerate() {
        let n = m.face_normal(fi);
        assert_eq!(f.mat_id == red, n.z > 0.9, "only the top cap is red (face {fi}, normal {n:?})");
    }
}
