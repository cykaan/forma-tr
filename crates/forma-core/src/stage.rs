//! Scene staging objects that are not geometry: punctual lights and cameras.
//!
//! They live beside parts in a [`crate::Scene`], take part in undo/rollback, and are exported to
//! `.glb` scenes as glTF cameras and `KHR_lights_punctual` lights.

/// Kind of punctual light (glTF `KHR_lights_punctual` types).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightKind {
    /// Directional light, like the sun: only its direction matters.
    Sun,
    /// Omnidirectional point light.
    Point,
    /// Cone-shaped spot light.
    Spot,
}

impl LightKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "sun" | "directional" | "gunes" | "güneş" => Some(Self::Sun),
            "point" | "nokta" | "lamba" => Some(Self::Point),
            "spot" | "spot_light" | "spotlight" => Some(Self::Spot),
            _ => None,
        }
    }

    pub fn gltf_type(self) -> &'static str {
        match self {
            Self::Sun => "directional",
            Self::Point => "point",
            Self::Spot => "spot",
        }
    }

    /// Sensible default intensity: lux for the sun, candela for point/spot lights.
    pub fn default_intensity(self) -> f64 {
        match self {
            Self::Sun => 3.0,
            Self::Point | Self::Spot => 20.0,
        }
    }
}

/// A punctual light in model coordinates (Z-up, model units).
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub kind: LightKind,
    /// Position (ignored for `Sun` except as the origin of its direction).
    pub at: [f64; 3],
    /// Point the light faces (used by `Sun` and `Spot`).
    pub target: [f64; 3],
    /// Linear RGB color in 0..1.
    pub color: [f64; 3],
    pub intensity: f64,
    /// Distance at which a point/spot light fades to zero; `None` = infinite.
    pub range: Option<f64>,
    /// Spot cone half-angles in degrees: (inner, outer).
    pub cone_deg: (f64, f64),
}

/// A perspective camera in model coordinates (Z-up, model units).
#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    pub at: [f64; 3],
    pub target: [f64; 3],
    /// Vertical field of view in degrees.
    pub fov_deg: f64,
    pub near: f64,
    pub far: Option<f64>,
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    (l > 1e-12 && l.is_finite()).then(|| [a[0] / l, a[1] / l, a[2] / l])
}

/// Map a Z-up model point to glTF space (Y-up when `yup`), scaled to metres by `k`.
pub fn to_gltf_point(p: [f64; 3], yup: bool, k: f64) -> [f64; 3] {
    if yup {
        [p[0] * k, p[2] * k, -p[1] * k]
    } else {
        [p[0] * k, p[1] * k, p[2] * k]
    }
}

/// Unit quaternion `[x, y, z, w]` turning a node so its local -Z axis points from `from` to `to`
/// (glTF cameras and lights look down -Z), keeping `up` as close to local +Y as possible.
/// Returns `None` when `from == to`.
pub fn look_rotation(from: [f64; 3], to: [f64; 3], up: [f64; 3]) -> Option<[f64; 4]> {
    let fwd = norm(sub(to, from))?;
    let z = [-fwd[0], -fwd[1], -fwd[2]];
    // If looking straight along `up`, pick another reference so the basis stays defined.
    let x = norm(cross(up, z)).or_else(|| {
        let alt = if up[2].abs() > 0.9 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
        norm(cross(alt, z))
    })?;
    let y = cross(z, x);
    // Rotation matrix columns are x, y, z -> quaternion.
    let (m00, m11, m22) = (x[0], y[1], z[2]);
    let trace = m00 + m11 + m22;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(y[2] - z[1]) / s, (z[0] - x[2]) / s, (x[1] - y[0]) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (y[0] + x[1]) / s, (z[0] + x[2]) / s, (y[2] - z[1]) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(y[0] + x[1]) / s, 0.25 * s, (z[1] + y[2]) / s, (z[0] - x[2]) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(z[0] + x[2]) / s, (z[1] + y[2]) / s, 0.25 * s, (x[1] - y[0]) / s]
    };
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    Some([q[0] / l, q[1] / l, q[2] / l, q[3] / l])
}

/// glTF JSON for the scene's cameras and lights: `(nodes, cameras, lights)`. Node indices start at
/// `first_node`; camera node `i` references camera `i`, light nodes reference light `j`.
pub fn gltf_stage(
    cameras: &[(&str, &Camera)],
    lights: &[(&str, &Light)],
    yup: bool,
    k: f64,
) -> (Vec<serde_json::Value>, Vec<serde_json::Value>, Vec<serde_json::Value>) {
    let up = if yup { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let mut nodes = Vec::new();
    let mut cams = Vec::new();
    let mut lts = Vec::new();
    for (name, c) in cameras {
        let at = to_gltf_point(c.at, yup, k);
        let tg = to_gltf_point(c.target, yup, k);
        let mut cam = serde_json::json!({
            "name": name,
            "type": "perspective",
            "perspective": {"yfov": c.fov_deg.to_radians(), "znear": c.near * k}
        });
        if let Some(f) = c.far {
            cam["perspective"]["zfar"] = serde_json::json!(f * k);
        }
        let mut node = serde_json::json!({"name": name, "camera": cams.len(), "translation": at});
        if let Some(q) = look_rotation(at, tg, up) {
            node["rotation"] = serde_json::json!(q);
        }
        cams.push(cam);
        nodes.push(node);
    }
    for (name, l) in lights {
        let at = to_gltf_point(l.at, yup, k);
        let tg = to_gltf_point(l.target, yup, k);
        let mut light = serde_json::json!({
            "name": name,
            "type": l.kind.gltf_type(),
            "color": l.color,
            "intensity": l.intensity,
        });
        if let (Some(r), LightKind::Point | LightKind::Spot) = (l.range, l.kind) {
            light["range"] = serde_json::json!(r * k);
        }
        if l.kind == LightKind::Spot {
            light["spot"] = serde_json::json!({
                "innerConeAngle": l.cone_deg.0.to_radians(),
                "outerConeAngle": l.cone_deg.1.to_radians(),
            });
        }
        let mut node = serde_json::json!({
            "name": name,
            "translation": at,
            "extensions": {"KHR_lights_punctual": {"light": lts.len()}}
        });
        if l.kind != LightKind::Point {
            if let Some(q) = look_rotation(at, tg, up) {
                node["rotation"] = serde_json::json!(q);
            }
        }
        lts.push(light);
        nodes.push(node);
    }
    (nodes, cams, lts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
        let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
        let u = [x, y, z];
        let uv = cross(u, v);
        let uuv = cross(u, uv);
        [
            v[0] + 2.0 * (w * uv[0] + uuv[0]),
            v[1] + 2.0 * (w * uv[1] + uuv[1]),
            v[2] + 2.0 * (w * uv[2] + uuv[2]),
        ]
    }

    #[test]
    fn look_rotation_points_minus_z_at_target() {
        let cases = [
            ([0.0, 0.0, 5.0], [0.0, 0.0, 0.0]),
            ([3.0, 2.0, 4.0], [0.0, 1.0, 0.0]),
            ([-2.0, 7.0, 1.0], [5.0, -1.0, 2.0]),
            ([0.0, 9.0, 0.0], [0.0, 0.0, 0.0]), // straight down the up axis
        ];
        for (from, to) in cases {
            let q = look_rotation(from, to, [0.0, 1.0, 0.0]).unwrap();
            let f = rotate(q, [0.0, 0.0, -1.0]);
            let want = norm(sub(to, from)).unwrap();
            for i in 0..3 {
                assert!((f[i] - want[i]).abs() < 1e-9, "{from:?}->{to:?}: {f:?} vs {want:?}");
            }
        }
        assert!(look_rotation([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 0.0]).is_none());
    }

    #[test]
    fn yup_conversion_matches_mesh_export() {
        assert_eq!(to_gltf_point([1.0, 2.0, 3.0], true, 1.0), [1.0, 3.0, -2.0]);
        assert_eq!(to_gltf_point([1.0, 2.0, 3.0], false, 0.001), [0.001, 0.002, 0.003]);
    }
}
