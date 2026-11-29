//! A CPU depth buffer for drawing faces and picking them (#98).
//!
//! [`rasterize`] draws every face triangle into a pixel grid with a depth
//! test, keeping per pixel the nearest face and its flat shade. The viewport
//! paints the shades in each face's region colour, and a pointer picks the
//! face stored under it, so the face drawn on top is always the face picked.
//! The grid agrees with [`crate::step_faces::pick_face`]: a pixel holds the
//! face the ray through its centre meets first.
use crate::step_faces::FaceGroup;

type Vec3 = [f64; 3];

/// An orthographic camera onto the faces, in raster pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Screen right, screen up and toward the viewer, as unit world vectors.
    pub right: Vec3,
    pub up: Vec3,
    pub back: Vec3,
    /// The model point drawn at `origin`.
    pub centre: Vec3,
    /// Pixel position of `centre`; y grows downward.
    pub origin: [f64; 2],
    /// Pixels per model unit.
    pub scale: f64,
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Camera {
    /// Pixel position of a model point and its depth toward the viewer.
    pub fn project(&self, v: Vec3) -> ([f64; 2], f64) {
        let d = std::array::from_fn(|i| v[i] - self.centre[i]);
        (
            [
                self.origin[0] + dot(d, self.right) * self.scale,
                self.origin[1] - dot(d, self.up) * self.scale,
            ],
            dot(d, self.back),
        )
    }

    /// The ray from in front of the model through pixel position `at`,
    /// `far` model units toward the viewer: its origin and direction.
    pub fn ray(&self, at: [f64; 2], far: f64) -> (Vec3, Vec3) {
        let x = (at[0] - self.origin[0]) / self.scale;
        let y = (self.origin[1] - at[1]) / self.scale;
        (
            std::array::from_fn(|i| {
                self.centre[i] + self.right[i] * x + self.up[i] * y + self.back[i] * far
            }),
            self.back.map(|c| -c),
        )
    }
}

/// No face at a pixel.
pub const NONE: u32 = u32::MAX;

/// The nearest face at each pixel and its shade (0 to 1, facing the viewer
/// is brightest), row by row from the top left.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceRaster {
    pub width: usize,
    pub height: usize,
    pub face: Vec<u32>,
    pub shade: Vec<f32>,
}

impl FaceRaster {
    /// The face drawn at pixel position `at`, if any.
    pub fn face_at(&self, at: [f64; 2]) -> Option<usize> {
        let (x, y) = (at[0].floor(), at[1].floor());
        if x < 0. || y < 0. || x >= self.width as f64 || y >= self.height as f64 {
            return None;
        }
        let face = self.face[y as usize * self.width + x as usize];
        (face != NONE).then_some(face as usize)
    }
}

/// Draw at most `limit` triangles of `faces` into a `width` × `height` grid,
/// sampling each pixel at its centre.
pub fn rasterize(
    faces: &[FaceGroup],
    camera: &Camera,
    width: usize,
    height: usize,
    limit: usize,
) -> FaceRaster {
    rasterize_shown(faces, &[], camera, width, height, limit)
}

/// As [`rasterize`], leaving out each face whose `shown` entry is false (a
/// hidden piece, #107): faces behind it are drawn and picked instead. A face
/// past the end of `shown` is drawn; hidden triangles do not count toward
/// `limit`.
pub fn rasterize_shown(
    faces: &[FaceGroup],
    shown: &[bool],
    camera: &Camera,
    width: usize,
    height: usize,
    limit: usize,
) -> FaceRaster {
    let mut raster = FaceRaster {
        width,
        height,
        face: vec![NONE; width * height],
        shade: vec![0.; width * height],
    };
    let mut depth = vec![f64::NEG_INFINITY; width * height];
    let triangles = faces
        .iter()
        .enumerate()
        .filter(|(index, _)| shown.get(*index).copied().unwrap_or(true))
        .flat_map(|(index, face)| face.triangles.iter().map(move |t| (index, t)))
        .take(limit);
    for (index, t) in triangles {
        let p = t.map(|v| camera.project(v));
        let ([x0, y0], z0) = p[0];
        let ([x1, y1], z1) = p[1];
        let ([x2, y2], z2) = p[2];
        // Twice the signed screen area; edge-on facets cover no pixel.
        let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
        if area.abs() < 1e-12 {
            continue;
        }
        let shade = {
            let (a, b): (Vec3, Vec3) = (
                std::array::from_fn(|i| t[1][i] - t[0][i]),
                std::array::from_fn(|i| t[2][i] - t[0][i]),
            );
            let n: Vec3 = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            let length = dot(n, n).sqrt();
            if length > 0. {
                (dot(n, camera.back) / length).abs() as f32
            } else {
                0.
            }
        };
        let column = |v: f64| (v - 0.5).ceil().max(0.) as usize;
        let (left, right) = (column(x0.min(x1).min(x2)), column(x0.max(x1).max(x2)));
        let (top, bottom) = (column(y0.min(y1).min(y2)), column(y0.max(y1).max(y2)));
        for y in top..bottom.min(height) {
            let py = y as f64 + 0.5;
            for x in left..right.min(width) {
                let px = x as f64 + 0.5;
                // Barycentric weights of the pixel centre.
                let b0 = ((x1 - px) * (y2 - py) - (x2 - px) * (y1 - py)) / area;
                let b1 = ((x2 - px) * (y0 - py) - (x0 - px) * (y2 - py)) / area;
                let b2 = 1. - b0 - b1;
                if b0 < 0. || b1 < 0. || b2 < 0. {
                    continue;
                }
                let z = b0 * z0 + b1 * z1 + b2 * z2;
                let i = y * width + x;
                if z > depth[i] {
                    depth[i] = z;
                    raster.face[i] = index as u32;
                    raster.shade[i] = shade;
                }
            }
        }
    }
    raster
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step_faces::pick_face;

    fn top_camera() -> Camera {
        Camera {
            right: [1., 0., 0.],
            up: [0., 1., 0.],
            back: [0., 0., 1.],
            centre: [0.; 3],
            origin: [50., 50.],
            scale: 2.,
        }
    }

    /// The face the ray through pixel `at` meets first.
    fn ray_pick(faces: &[FaceGroup], camera: &Camera, at: [f64; 2]) -> Option<usize> {
        let (origin, direction) = camera.ray(at, 1000.);
        pick_face(faces, origin, direction)
    }

    #[test]
    fn the_face_drawn_on_top_is_the_face_picked_for_long_thin_triangles() {
        // Face 0: a long sliver whose left end (z = 10) is near the viewer
        // and right end (z = -30) far, so its centre lies behind face 1;
        // face 1: a small flat triangle at z = 0 under the sliver's near end.
        // Sorting facets by centre draws face 1 over the sliver's near end.
        let faces = vec![
            FaceGroup {
                triangles: vec![[[-20., -1., 10.], [-20., 1., 10.], [20., 0., -30.]]],
            },
            FaceGroup {
                triangles: vec![[[-22., -3., 0.], [-22., 3., 0.], [-16., 0., 0.]]],
            },
        ];
        let camera = top_camera();
        let raster = rasterize(&faces, &camera, 100, 100, usize::MAX);
        // Model (-18.75, -0.25): the sliver at z = 8.75 over face 1 at 0.
        let at = [12.5, 50.5];
        assert_eq!(ray_pick(&faces, &camera, at), Some(0));
        assert_eq!(raster.face_at(at), Some(0), "drawn on top = picked");
        // Left of the sliver only face 1 is there.
        assert_eq!(raster.face_at([8.5, 54.5]), Some(1));
        assert_eq!(ray_pick(&faces, &camera, [8.5, 54.5]), Some(1));
        // Outside both: nothing, and off the grid: nothing.
        assert_eq!(raster.face_at([95.5, 95.5]), None);
        assert_eq!(raster.face_at([-1., 5.]), None);
        // Flat facets facing the viewer are brightest.
        let i = 54 * 100 + 8;
        assert!((raster.shade[i] - 1.).abs() < 1e-6, "{}", raster.shade[i]);
    }

    #[test]
    fn every_pixel_holds_the_face_its_ray_meets_first() {
        let faces = crate::step_faces::tests::cylinder_faces();
        // An oblique view: the cap, both wall halves and silhouette edges.
        let (yaw, pitch) = (0.65_f64, 0.45_f64);
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let camera = Camera {
            right: [cy, -sy, 0.],
            up: [sy * sp, cy * sp, cp],
            back: [-sy * cp, -cy * cp, sp],
            centre: [0., 0., 15.],
            origin: [60., 60.],
            scale: 3.,
        };
        let raster = rasterize(&faces, &camera, 120, 120, usize::MAX);
        let (mut covered, mut differ) = (0, 0);
        let mut seen = [false; 4];
        for y in 0..120 {
            for x in 0..120 {
                let at = [x as f64 + 0.5, y as f64 + 0.5];
                let drawn = raster.face_at(at);
                if let Some(f) = drawn {
                    covered += 1;
                    seen[f] = true;
                }
                if drawn != ray_pick(&faces, &camera, at) {
                    differ += 1;
                }
            }
        }
        assert!(covered > 2000, "{covered}");
        assert_eq!(
            seen,
            [false, true, true, true],
            "top cap and both wall halves"
        );
        // Only pixel centres on a shared edge may round either way.
        assert!(differ * 200 < covered, "{differ} of {covered} differ");
        // The limit leaves triangles out.
        let none = rasterize(&faces, &camera, 120, 120, 0);
        assert!(none.face.iter().all(|&f| f == NONE));
    }

    #[test]
    fn a_hidden_face_is_left_out_and_the_face_behind_it_is_drawn() {
        let faces = crate::step_faces::tests::cylinder_faces();
        let camera = top_camera();
        let all = rasterize(&faces, &camera, 100, 100, usize::MAX);
        let centre = [50.5, 50.5];
        let top = all.face_at(centre).expect("a face at the centre");
        let mut shown = vec![true; faces.len()];
        shown[top] = false;
        let hidden = rasterize_shown(&faces, &shown, &camera, 100, 100, usize::MAX);
        assert!(hidden.face.iter().all(|&f| f as usize != top));
        let behind = hidden.face_at(centre).expect("the face behind");
        assert_ne!(behind, top);
        // Nothing shown: nothing drawn.
        let none = rasterize_shown(
            &faces,
            &vec![false; faces.len()],
            &camera,
            100,
            100,
            usize::MAX,
        );
        assert!(none.face.iter().all(|&f| f == NONE));
        // Hidden triangles do not use up the limit: the last face alone,
        // capped at its own triangle count, is drawn whole. From the side,
        // where the wall half shows.
        let camera = Camera {
            right: [1., 0., 0.],
            up: [0., 0., 1.],
            back: [0., -1., 0.],
            centre: [0., 0., 15.],
            origin: [50., 50.],
            scale: 2.,
        };
        let last = faces.len() - 1;
        let mut only_last = vec![false; faces.len()];
        only_last[last] = true;
        let whole = rasterize_shown(&faces, &only_last, &camera, 100, 100, usize::MAX);
        let capped = rasterize_shown(
            &faces,
            &only_last,
            &camera,
            100,
            100,
            faces[last].triangles.len(),
        );
        assert!(whole.face.iter().any(|&f| f as usize == last));
        assert_eq!(capped, whole);
    }
}
