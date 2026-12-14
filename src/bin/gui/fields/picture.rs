//! Painting a Results picture: the scene of the drawn Planes and boundary
//! for one result, its colour range, and the picture with its colour bar
//! and time label, shared by the view and Export video (#143).

use super::*;

/// Viridis (CC0; Smith, van der Walt and Firing), sampled at 9 stops.
pub(crate) fn color(t: f64) -> Color32 {
    const STOPS: [[u8; 3]; 9] = [
        [68, 1, 84],
        [71, 44, 122],
        [59, 81, 139],
        [44, 113, 142],
        [33, 144, 141],
        [39, 173, 129],
        [92, 200, 99],
        [170, 220, 50],
        [253, 231, 37],
    ];
    let x = t.clamp(0.0, 1.0) * 8.0;
    let i = (x.floor() as usize).min(7);
    let f = x - i as f64;
    let c: [u8; 3] = std::array::from_fn(|k| {
        (STOPS[i][k] as f64 + (STOPS[i + 1][k] as f64 - STOPS[i][k] as f64) * f).round() as u8
    });
    Color32::from_rgb(c[0], c[1], c[2])
}
pub(super) fn patch_color(kind: PatchKind) -> Color32 {
    match kind {
        PatchKind::Inlet => Color32::from_rgba_unmultiplied(70, 130, 255, 120),
        PatchKind::Outlet => Color32::from_rgba_unmultiplied(255, 140, 0, 120),
        PatchKind::Wall | PatchKind::Other => Color32::from_rgba_unmultiplied(170, 170, 170, 26),
    }
}

/// A boundary face coloured by the field, translucent so the section inside
/// stays visible.
pub(super) fn boundary_tint(c: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 110)
}

pub(super) fn boundary_faces(mesh: &Mesh) -> impl Iterator<Item = (usize, PatchKind)> + '_ {
    mesh.patches
        .iter()
        .flat_map(|p| (p.start..p.start + p.len).map(move |f| (f, p.kind)))
}

/// The colour range: from `range_from` (the selected slice), or over every
/// drawn section; the field's own range when none has values.
pub(super) fn slice_range(
    sections: &[(u32, &Section)],
    range_from: Option<(&str, &Section)>,
    field: &Field,
) -> ([f64; 2], Option<String>) {
    let stats: Vec<_> = match range_from {
        Some((name, s)) => {
            return match s.stats(field) {
                Some(s) => ([s.min, s.max], Some(format!("{name} range"))),
                None => (field.range, Some(FIELD_RANGE.into())),
            };
        }
        None => sections
            .iter()
            .filter_map(|(_, s)| s.stats(field))
            .collect(),
    };
    if stats.is_empty() {
        // Nothing drawn to scale by: the whole field's range.
        return (field.range, Some(FIELD_RANGE.into()));
    }
    let range = stats
        .iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |r, s| {
            [r[0].min(s.min), r[1].max(s.max)]
        });
    (range, None)
}

/// The scene's colour range and its legend label: the slices' range (as
/// the colour range choice says), with the boundary's owner cells when the
/// boundary is coloured by the field.
pub(super) fn scene_range(
    mesh: &Mesh,
    sections: &[(u32, &Section)],
    range_from: Option<(&str, &Section)>,
    field: &Field,
    boundary: Boundary,
) -> ([f64; 2], String) {
    let (mut range, named) = slice_range(sections, range_from, field);
    let has_values = named.as_deref() != Some(FIELD_RANGE);
    let mut range_label = named.unwrap_or_else(|| "visible planes range".into());
    if boundary == Boundary::Field {
        // One scale for the slices and the boundary faces' owner cells.
        if !has_values {
            range = [f64::INFINITY, f64::NEG_INFINITY];
        }
        for (f, _) in boundary_faces(mesh) {
            let v = field.values[mesh.owner[f] as usize];
            range = [range[0].min(v), range[1].max(v)];
        }
        range_label = if !has_values {
            "boundary range".into()
        } else if range_from.is_some() {
            format!("{range_label} and boundary")
        } else {
            "planes and boundary range".into()
        };
    }
    (range, range_label)
}

/// [`scene_range`] over every frame of an Animation: one range for all of
/// them, so a colour means the same value on each (#140).
pub(super) fn frames_range(
    mesh: &Mesh,
    sections: &[(u32, &Section)],
    range_from: Option<(&str, &Section)>,
    frames: &[Arc<Field>],
    boundary: Boundary,
) -> ([f64; 2], String) {
    let mut label = String::new();
    let range = frames
        .iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |r, field| {
            let (range, named) = scene_range(mesh, sections, range_from, field, boundary);
            if label.is_empty() {
                label = named;
            }
            [r[0].min(range[0]), r[1].max(range[1])]
        });
    (range, format!("{label} over all frames"))
}

pub(super) fn build_scene(
    mesh: &Mesh,
    sections: &[(u32, &Section)],
    (range, range_label): ([f64; 2], String),
    field: &Field,
    boundary: Boundary,
    key: SceneKey,
) -> Scene {
    let local = |p: &[f64; 3]| local(&mesh.bounds, p);
    let t_of = |value: f64| {
        if range[1] > range[0] {
            (value - range[0]) / (range[1] - range[0])
        } else {
            0.5
        }
    };
    let mut scene = Scene {
        key,
        positions: Vec::new(),
        colors: Vec::new(),
        triangles: Vec::new(),
        slice_polygons: Vec::new(),
        plane_vertices: Vec::new(),
        boundary_thinned: false,
        range,
        range_label,
        #[cfg(test)]
        values: Vec::new(),
    };
    for (id, section) in sections {
        scene.slice_polygons.push((*id, section.len()));
        for k in 0..section.len() {
            let poly = section.polygon(k);
            let value = field.values[section.cells[k] as usize];
            #[cfg(test)]
            scene.values.push(value);
            let c = color(t_of(value));
            let mut centroid = [0.0; 3];
            for p in poly {
                for i in 0..3 {
                    centroid[i] += p[i] / poly.len() as f64;
                }
            }
            let base = scene.positions.len() as u32;
            scene.positions.push(local(&centroid));
            scene.colors.push(c);
            for p in poly {
                scene.positions.push(local(p));
                scene.colors.push(c);
            }
            let n = poly.len() as u32;
            for j in 0..n {
                scene
                    .triangles
                    .push([base, base + 1 + j, base + 1 + (j + 1) % n]);
            }
        }
        scene
            .plane_vertices
            .push((*id, scene.positions.len() as u32));
    }
    if boundary != Boundary::Off {
        let total: usize = boundary_faces(mesh)
            .map(|(f, _)| mesh.faces.face(f).len() - 2)
            .sum();
        let stride = total.div_ceil(MAX_BOUNDARY_TRIANGLES).max(1);
        scene.boundary_thinned = stride > 1;
        for patch in &mesh.patches {
            for f in (patch.start..patch.start + patch.len).step_by(stride) {
                let c = match boundary {
                    Boundary::Field => {
                        boundary_tint(color(t_of(field.values[mesh.owner[f] as usize])))
                    }
                    _ => patch_color(patch.kind),
                };
                let face = mesh.faces.face(f);
                let base = scene.positions.len() as u32;
                for &v in face {
                    scene.positions.push(local(&mesh.points[v as usize]));
                    scene.colors.push(c);
                }
                for j in 1..face.len() as u32 - 1 {
                    scene.triangles.push([base, base + j, base + j + 1]);
                }
            }
        }
    }
    scene
}

/// A point of the mesh, in metres, where the scene puts it: centred on the
/// mesh and scaled to unit extent.
pub(super) fn local(bounds: &[[f64; 3]; 2], p: &[f64; 3]) -> [f32; 3] {
    let [lo, hi] = bounds;
    let extent = extent(bounds);
    std::array::from_fn(|i| ((p[i] - 0.5 * (lo[i] + hi[i])) / extent) as f32)
}

/// The largest side of `bounds`, in metres; never zero.
pub(super) fn extent(bounds: &[[f64; 3]; 2]) -> f64 {
    let [lo, hi] = bounds;
    (0..3).map(|i| hi[i] - lo[i]).fold(0.0, f64::max).max(1e-30)
}

/// The diagonal of `bounds`, in metres.
pub(super) fn diagonal(bounds: &[[f64; 3]; 2]) -> f64 {
    let [lo, hi] = bounds;
    (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt()
}

/// The view's orthographic camera: where a scene position is drawn in a
/// rect, and how far towards the viewer it is.
pub(super) struct Projection {
    right: [f32; 3],
    up: [f32; 3],
    back: [f32; 3],
    centre: egui::Pos2,
    scale: f32,
}

impl Projection {
    /// `orientation` is the camera's yaw, pitch and roll.
    pub(super) fn new(
        rect: Rect,
        orientation: (f64, f64, f64),
        zoom: f32,
        pan: egui::Vec2,
    ) -> Self {
        let axes = crate::view_axes(orientation);
        Self {
            right: axes.right.map(|v| v as f32),
            up: axes.up.map(|v| v as f32),
            back: axes.back.map(|v| v as f32),
            centre: rect.center() + pan,
            scale: rect.width().min(rect.height()) * 0.8 * zoom,
        }
    }
    /// Where scene position `p` is drawn.
    pub(super) fn screen(&self, p: &[f32; 3]) -> egui::Pos2 {
        self.centre
            + vec2(
                dot(p, &self.right) * self.scale,
                -dot(p, &self.up) * self.scale,
            )
    }
    /// How far towards the viewer scene position `p` is.
    pub(super) fn depth(&self, p: &[f32; 3]) -> f32 {
        dot(p, &self.back)
    }
}

fn dot(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Orthographic projection, triangles drawn far to near (painter's order).
pub(super) fn project(
    scene: &Scene,
    rect: Rect,
    orientation: (f64, f64, f64),
    zoom: f32,
    pan: egui::Vec2,
) -> egui::Mesh {
    let camera = Projection::new(rect, orientation, zoom, pan);
    let depth: Vec<f32> = scene.positions.iter().map(|p| camera.depth(p)).collect();
    let mut order: Vec<u32> = (0..scene.triangles.len() as u32).collect();
    order.sort_unstable_by(|a, b| {
        let d = |t: u32| {
            let t = scene.triangles[t as usize];
            depth[t[0] as usize] + depth[t[1] as usize] + depth[t[2] as usize]
        };
        d(*a).total_cmp(&d(*b))
    });
    let mut out = egui::Mesh::default();
    out.vertices.reserve(scene.positions.len());
    for (p, c) in scene.positions.iter().zip(&scene.colors) {
        out.colored_vertex(camera.screen(p), *c);
    }
    out.indices.reserve(order.len() * 3);
    for t in order {
        out.indices.extend_from_slice(&scene.triangles[t as usize]);
    }
    out
}

/// The colour legend's texts and range, in the unit it shows.
pub(super) struct Legend {
    pub(super) title: String,
    pub(super) range: [f64; 2],
    pub(super) label: String,
}

/// The view's picture: background, the projected slices and boundary, the
/// colour bar, an Animation's time and the thinned-boundary note. The screen
/// and Export video (#143) both paint it, so a file shows what the view
/// shows. Returns the legend's bounds.
pub(super) fn paint_picture(
    painter: &egui::Painter,
    rect: Rect,
    mesh: Arc<egui::Mesh>,
    legend: &Legend,
    time: Option<&str>,
    thinned: bool,
) -> Option<Rect> {
    painter.rect_filled(rect, 0, Color32::from_gray(24));
    painter.add(egui::Shape::mesh(mesh));
    let bounds = color_bar(painter, rect, legend.range, &legend.label, &legend.title);
    if let Some(time) = time {
        crate::animation::paint_time(painter, rect, time);
    }
    if thinned {
        painter.text(
            rect.left_bottom() + vec2(10.0, -10.0),
            egui::Align2::LEFT_BOTTOM,
            "Boundary drawn thinned for speed",
            egui::FontId::proportional(12.0),
            Color32::LIGHT_GRAY,
        );
    }
    bounds
}

/// What the view draws, kept when an export starts (#143): the Planes'
/// cuts, the boundary, the colour range over all frames, the legend and
/// the camera. Each frame is painted from it with that frame's values, so
/// moving a Plane or turning the view meanwhile never changes the file.
pub(super) struct Still {
    pub(super) mesh: Arc<Mesh>,
    pub(super) sections: Vec<(u32, Arc<Section>)>,
    pub(super) boundary: Boundary,
    pub(super) range: crate::animation::ColourRange,
    pub(super) legend: Legend,
    pub(super) camera: ((f64, f64, f64), f32, egui::Vec2),
}

impl Still {
    /// Paints one frame into `rect`, as the view would at that size.
    pub(super) fn paint(&self, painter: &egui::Painter, rect: Rect, field: &Field, time: &str) {
        let sections: Vec<(u32, &Section)> = self
            .sections
            .iter()
            .map(|(id, s)| (*id, s.as_ref()))
            .collect();
        let key = SceneKey {
            sections: Vec::new(),
            field: 0,
            boundary: self.boundary,
            range: None,
            user_range: None,
        };
        let scene = build_scene(
            &self.mesh,
            &sections,
            self.range.clone(),
            field,
            self.boundary,
            key,
        );
        let (orientation, zoom, pan) = self.camera;
        let mesh = project(&scene, rect, orientation, zoom, pan);
        paint_picture(
            painter,
            rect,
            Arc::new(mesh),
            &self.legend,
            Some(time),
            scene.boundary_thinned,
        );
    }
}

/// The colour legend, top left of the view: the compass holds the top right
/// (#131). Returns its bounds (bar and labels), if it fits.
pub(super) fn color_bar(
    painter: &egui::Painter,
    rect: Rect,
    range: [f64; 2],
    range_label: &str,
    title: &str,
) -> Option<Rect> {
    // Below the "Computing slices…" note; clear of the bottom-left note.
    let height = (rect.height() * 0.5)
        .min(rect.height() - 120.0)
        .clamp(40.0, 260.0);
    let bar = Rect::from_min_size(
        pos2(rect.left() + 16.0, rect.top() + 48.0),
        vec2(16.0, height),
    );
    if !rect.contains_rect(bar) {
        return None;
    }
    let mut mesh = egui::Mesh::default();
    const STEPS: usize = 32;
    for s in 0..=STEPS {
        let t = s as f64 / STEPS as f64;
        let y = bar.bottom() - bar.height() * t as f32;
        let c = color(t);
        mesh.colored_vertex(pos2(bar.left(), y), c);
        mesh.colored_vertex(pos2(bar.right(), y), c);
        if s > 0 {
            let i = (2 * s) as u32;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i + 1, i);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    let font = egui::FontId::proportional(12.0);
    let mut bounds = bar;
    bounds = bounds.union(painter.text(
        bar.left_top() - vec2(0.0, 6.0),
        egui::Align2::LEFT_BOTTOM,
        title,
        font.clone(),
        Color32::WHITE,
    ));
    bounds = bounds.union(painter.text(
        bar.right_top() + vec2(4.0, 0.0),
        egui::Align2::LEFT_TOP,
        number(range[1]),
        font.clone(),
        Color32::WHITE,
    ));
    bounds = bounds.union(painter.text(
        bar.right_bottom() + vec2(4.0, 0.0),
        egui::Align2::LEFT_BOTTOM,
        number(range[0]),
        font.clone(),
        Color32::WHITE,
    ));
    bounds = bounds.union(painter.text(
        bar.left_bottom() + vec2(0.0, 6.0),
        egui::Align2::LEFT_TOP,
        range_label,
        font,
        Color32::LIGHT_GRAY,
    ));
    Some(bounds)
}
