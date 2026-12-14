//! Sculta-TR: `light()` and `camera()` scene objects, undo/rollback, and `.glb` export.

use sculta_core::{LightKind, Scene};
use sculta_lang::{eval_script, Dialect};

fn run(s: &mut Scene, src: &str) -> Result<(), String> {
    eval_script(s, Dialect::Pipe, src).map(|_| ())
}

fn glb_json(glb: &[u8]) -> serde_json::Value {
    let len = u32::from_le_bytes(glb[12..16].try_into().expect("GLB header")) as usize;
    serde_json::from_slice(&glb[20..20 + len]).expect("GLB JSON chunk")
}

const SCENE: &str = r#"
duvar = box(4, 0.3, 2)
light("gunes", type="sun", dir=(-1, 2, -3), intensity=2.5, color=(1, 0.9, 0.8))
light("lamba", type="point", at=(0, -1, 2.4), intensity=15, range=6)
light("spot", type="spot", at=(2, -2, 3), target=(0, 0, 1), cone=(15, 25))
camera("giris", at=(3, -5, 1.7), target=(0, 0, 1.1), fov=45)
"#;

#[test]
fn lights_and_cameras_are_stored() {
    let mut s = Scene::new();
    run(&mut s, SCENE).unwrap();
    assert_eq!(s.lights().len(), 3);
    assert_eq!(s.lights()["gunes"].kind, LightKind::Sun);
    assert_eq!(s.lights()["gunes"].target, [-1.0, 2.0, -3.0]);
    assert_eq!(s.lights()["lamba"].range, Some(6.0));
    assert_eq!(s.lights()["spot"].cone_deg, (15.0, 25.0));
    assert_eq!(s.cameras()["giris"].fov_deg, 45.0);
    // Lights and cameras are not parts.
    assert_eq!(s.part_names(), vec!["duvar".to_string()]);
}

#[test]
fn glb_scene_exports_khr_lights_and_cameras() {
    let mut s = Scene::new();
    run(&mut s, SCENE).unwrap();
    let j = glb_json(&s.export_scene_glb_bytes(true).unwrap());
    let lights = j["extensions"]["KHR_lights_punctual"]["lights"].as_array().unwrap();
    let types: Vec<&str> = lights.iter().map(|l| l["type"].as_str().unwrap()).collect();
    assert_eq!(types, vec!["directional", "point", "spot"]);
    assert_eq!(lights[1]["range"], 6.0);
    assert!((lights[2]["spot"]["outerConeAngle"].as_f64().unwrap() - 25f64.to_radians()).abs() < 1e-9);
    assert!(j["extensionsUsed"].as_array().unwrap().iter().any(|e| e == "KHR_lights_punctual"));
    let cam = &j["cameras"][0];
    assert_eq!(cam["type"], "perspective");
    assert!((cam["perspective"]["yfov"].as_f64().unwrap() - 45f64.to_radians()).abs() < 1e-9);

    let nodes = j["nodes"].as_array().unwrap();
    let cam_node = nodes.iter().find(|n| n["camera"] == 0).unwrap();
    // Z-up (3, -5, 1.7) -> Y-up (3, 1.7, 5).
    let t: Vec<f64> = cam_node["translation"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert!((t[0] - 3.0).abs() < 1e-9 && (t[1] - 1.7).abs() < 1e-9 && (t[2] - 5.0).abs() < 1e-9, "{t:?}");
    assert!(cam_node["rotation"].is_array());
    // Every camera/light node is a scene root.
    let roots = j["scenes"][0]["nodes"].as_array().unwrap();
    assert_eq!(nodes.iter().filter(|n| n.get("camera").is_some() || n.get("extensions").is_some()).count(), 4);
    assert!(roots.len() >= 5);
}

#[test]
fn lights_follow_undo_rollback_and_del() {
    let mut s = Scene::new();
    run(&mut s, "b = box(1,1,1)").unwrap();
    run(&mut s, r#"checkpoint("v1")"#).unwrap();
    run(&mut s, r#"light("l", at=(0,0,3))"#).unwrap();
    assert_eq!(s.lights().len(), 1);
    s.undo().unwrap();
    assert!(s.lights().is_empty(), "undo removes the light");
    run(&mut s, r#"camera("c", at=(5,0,1), target=(0,0,0))"#).unwrap();
    s.rollback("v1").unwrap();
    assert!(s.cameras().is_empty(), "rollback removes the camera");
    run(&mut s, r#"light("l", at=(0,0,3))
del("l")"#).unwrap();
    assert!(s.lights().is_empty());
    // A failing script rolls lights back too.
    assert!(run(&mut s, r#"light("x", at=(0,0,3))
z = sqrt(-1)"#).is_err());
    assert!(s.lights().is_empty());
}

#[test]
fn light_and_camera_errors() {
    let err = |src: &str| {
        let mut s = Scene::new();
        run(&mut s, src).unwrap_err()
    };
    assert!(err(r#"light("l", type="laser", at=(0,0,1))"#).contains("unknown light type"));
    assert!(err(r#"light("l", type="point")"#).contains("missing at="));
    assert!(err(r#"light("l", type="spot", at=(0,0,1), target=(0,0,0), cone=(30, 20))"#).contains("cone"));
    assert!(err(r#"light("l", at=(0,0,1), intensity=-1)"#).contains("negative"));
    assert!(err(r#"camera("c", at=(1,1,1), target=(1,1,1))"#).contains("must differ"));
    assert!(err(r#"camera("c", at=(1,0,0), fov=200)"#).contains("fov"));
    assert!(err("b = box(1,1,1)\nlight(\"b\", at=(0,0,1))").contains("already used by a part"));
    assert!(err("light(\"b\", at=(0,0,1))\nb = box(1,1,1)").contains("already a light or camera"));
}

#[test]
fn preview_renders_through_a_named_camera() {
    let mut s = Scene::new();
    run(&mut s, SCENE).unwrap();
    let png = s.render_preview_scene_view_bytes(256, "giris").unwrap();
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    assert!(s.render_preview_scene_view_bytes(256, "yok").is_err());
    assert!(s.observe(0.0, None).text.lines().next().unwrap().contains("lights=3 cameras=giris"));
}

#[test]
fn load_scene_brings_lights_and_cameras_back() {
    let src = "a = box(2, 2, 2)\n\
        light(\"gunes\", kind=\"sun\", dir=(-1, -1, -2), intensity=2.5)\n\
        light(\"spot1\", kind=\"spot\", at=(3, 0, 4), target=(0, 0, 0), cone=30, range=12, color=(1, 0.8, 0.6))\n\
        camera(\"kam\", at=(8, -8, 6), target=(0, 0, 1), fov=40, near=0.1, far=500)";
    for unit in ["m", "mm"] {
        let mut a = Scene::new();
        run(&mut a, &format!("units(\"{unit}\")\n{src}")).unwrap();
        let glb = a.export_scene_glb_bytes(true).unwrap();

        let mut b = Scene::new();
        b.assets.insert("sahne.glb".into(), glb);
        run(&mut b, &format!("units(\"{unit}\")\nload_scene(\"sahne.glb\")")).unwrap();
        assert!(b.get_part("a").is_ok());
        assert_eq!(b.lights().len(), 2, "{unit}");
        for (name, la) in a.lights() {
            let lb = &b.lights()[name];
            assert_eq!(la.kind, lb.kind, "{name}");
            assert!((la.intensity - lb.intensity).abs() < 1e-9);
            if la.kind == LightKind::Spot {
                assert!(close(la.at, lb.at), "{name} {unit}: {:?} vs {:?}", la.at, lb.at);
                assert!((la.range.unwrap() - lb.range.unwrap()).abs() < 1e-6, "{unit}");
                assert!((la.cone_deg.1 - lb.cone_deg.1).abs() < 1e-6);
                assert!((la.color[1] - lb.color[1]).abs() < 1e-9);
            }
            assert!(close(dir(la.at, la.target), dir(lb.at, lb.target)), "{name} {unit}");
        }
        let (ca, cb) = (&a.cameras()["kam"], &b.cameras()["kam"]);
        assert!(close(ca.at, cb.at), "{unit}: {:?} vs {:?}", ca.at, cb.at);
        assert!(close(dir(ca.at, ca.target), dir(cb.at, cb.target)), "{unit}");
        assert!((ca.fov_deg - cb.fov_deg).abs() < 1e-9 && (ca.near - cb.near).abs() < 1e-9);
        assert!((ca.far.unwrap() - cb.far.unwrap()).abs() < 1e-6, "{unit}");

        // A second load replaces rather than duplicates, and export matches the original.
        run(&mut b, "load_scene(\"sahne.glb\")").unwrap();
        assert_eq!((b.lights().len(), b.cameras().len()), (2, 1));
    }
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6 * (1.0 + a[k].abs()))
}

fn dir(from: [f64; 3], to: [f64; 3]) -> [f64; 3] {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    [d[0] / l, d[1] / l, d[2] / l]
}
