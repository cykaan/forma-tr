//! Forma-TR fixes found by random-script testing after merging upstream (2026-12).

use forma_core::invariants::MeshInvariants;
use forma_core::Scene;
use forma_lang::{eval_script, Dialect};

/// Forma-TR: a dense union left a 4-edge crack where two seam points nearly coincided; the
/// boolean now welds such cracks shut instead of returning an open surface.
#[test]
fn dense_union_crack_is_welded_shut() {
    let mut s = Scene::new();
    eval_script(
        &mut s,
        Dialect::Pipe,
        "x = sphere(1.60) | subsurf(1) | subsurf(1) | subsurf(1) | add(cyl(1.19,3.14), at=(-0.72,-1.00,-2.34))",
    )
    .unwrap();
    let inv = MeshInvariants::compute(s.get_part("x").unwrap());
    assert!(inv.watertight && inv.non_manifold_edges == 0, "{inv:?}");
}

/// Forma-TR: a bevel whose width collapses to ~0 must not tear a closed solid open.
#[test]
fn bevel_never_opens_a_closed_solid() {
    let mut s = Scene::new();
    let err = eval_script(
        &mut s,
        Dialect::Pipe,
        "x = torus(0.69,0.39) | cut(torus(0.70,0.20), at=(-0.89,-1.57,-0.02)) | bevel(\"all\", 0.10)",
    )
    .unwrap_err();
    assert!(err.contains("would leave an open surface"), "{err}");
    eval_script(&mut s, Dialect::Pipe, "y = box(2, 2, 1) | bevel(\"all\", 0.2)").unwrap();
}
