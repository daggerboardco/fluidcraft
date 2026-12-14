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

/// The colour scheme of the legend's Options dialog (#328): the spectrum
/// as it is, its reverse, or a grey ramp either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ColorOption {
    /// The viridis spectrum, low values dark.
    #[default]
    Normal,
    /// The spectrum reversed: low values bright.
    Inverted,
    /// A grey ramp: low values black, high values white.
    BlackToWhite,
    /// A grey ramp reversed: low values white, high values black.
    WhiteToBlack,
}

impl ColorOption {
    /// The entries of the "Colour options" combo, in order.
    pub(super) const ENTRIES: [&'static str; 4] =
        ["Normal", "Inverted", "Black to white", "White to black"];

    /// The entry's name, as the combo shows it.
    pub(super) fn name(self) -> &'static str {
        Self::ENTRIES[self as usize]
    }

    /// The entry from its combo index, clamped to the last.
    pub(super) fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Inverted,
            2 => Self::BlackToWhite,
            3 => Self::WhiteToBlack,
            _ => Self::Normal,
        }
    }
}

/// How the scene is coloured and the legend labelled (#328, #329): the
/// "Levels and coloring" and "Label format" groups of the legend's Options
/// dialog. Continuous colouring is the default: today's smooth spectrum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Colouring {
    /// Levels: the applied range shown as discrete gradations instead of a
    /// smooth spectrum (#328).
    pub levels: bool,
    /// The most legend labels; in Levels mode, the number of gradations
    /// (#328).
    pub max_labels: u32,
    /// The colour scheme (#328).
    pub color: ColorOption,
    /// Contour lines between cells of differing gradations (#328).
    pub contours: bool,
    /// The minimum pixels between legend labels (#329).
    pub min_pixels: u32,
    /// The decimal places of the legend labels (#329).
    pub decimals: u32,
}

impl Default for Colouring {
    fn default() -> Self {
        Self {
            levels: false,
            max_labels: 8,
            color: ColorOption::Normal,
            contours: false,
            min_pixels: 24,
            decimals: 2,
        }
    }
}

impl Colouring {
    /// The colour of a normalised value `t` (0 low, 1 high) under the
    /// scheme (#328).
    pub(super) fn shade(&self, t: f64) -> Color32 {
        match self.color {
            ColorOption::Normal => color(t),
            ColorOption::Inverted => color(1.0 - t),
            ColorOption::BlackToWhite => Color32::from_gray((t.clamp(0.0, 1.0) * 255.0) as u8),
            ColorOption::WhiteToBlack => {
                Color32::from_gray(((1.0 - t.clamp(0.0, 1.0)) * 255.0) as u8)
            }
        }
    }

    /// The gradation of a normalised value `t` in Levels mode: the index of
    /// the band of `max_labels` equal bands it falls in (#328).
    fn band(&self, t: f64) -> usize {
        let bands = (self.max_labels as usize).clamp(2, 64);
        ((t.clamp(0.0, 1.0) * bands as f64) as usize).min(bands - 1)
    }

    /// The normalised value at the middle of a gradation (#328).
    fn band_center(&self, band: usize) -> f64 {
        let bands = (self.max_labels as usize).clamp(2, 64);
        (band as f64 + 0.5) / bands as f64
    }

    /// The normalised value drawn for `t`: its gradation's middle in Levels
    /// mode, else `t` itself (#328).
    fn quantized(&self, t: f64) -> f64 {
        if self.levels {
            self.band_center(self.band(t))
        } else {
            t
        }
    }

    /// The legend's label positions along the bar (0 at the bottom, 1 at
    /// the top): in Levels mode the gradation boundaries, else evenly
    /// spaced values. The count auto-adjusts to the bar's height at
    /// `min_pixels` spacing and never exceeds `max_labels` (#328, #329).
    pub(super) fn label_ts(&self, height: f32) -> Vec<f64> {
        let max = (self.max_labels as usize).clamp(2, 64);
        let spacing = (self.min_pixels as f32).max(1.0);
        let fit = ((height / spacing).floor() as usize).max(2);
        let count = fit.min(max);
        if count < 2 {
            return vec![0.0, 1.0];
        }
        if self.levels {
            // The gradation boundaries, thinned to the count that fits:
            // boundary i of the bands, keeping both ends.
            let bands = max;
            (0..count)
                .map(|i| {
                    let b = (i * bands + (count - 1) / 2) / (count - 1);
                    b as f64 / bands as f64
                })
                .collect()
        } else {
            (0..count).map(|i| i as f64 / (count - 1) as f64).collect()
        }
    }

    /// A legend label's value in the legend's unit, at position `t` of
    /// `range`, with `decimals` decimal places (#329).
    pub(super) fn format_label(&self, range: [f64; 2], t: f64) -> String {
        let v = if range[1] > range[0] {
            range[0] + t * (range[1] - range[0])
        } else {
            range[0]
        };
        format!("{:.*}", self.decimals as usize, v)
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
    colouring: &Colouring,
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
        contours: Vec::new(),
        #[cfg(test)]
        values: Vec::new(),
    };
    for (id, section) in sections {
        scene.slice_polygons.push((*id, section.len()));
        // The contour lines (#328): between cells of differing gradations,
        // found by the edges the cells share.
        let mut bands_per_cell: Vec<usize> = Vec::new();
        // Each shared edge's key and the cells that hold it.
        type Edge = (usize, [f32; 3], [f32; 3]);
        type EdgeCells = std::collections::HashMap<[i64; 6], Vec<Edge>>;
        let mut edge_cells: EdgeCells = std::collections::HashMap::new();
        for k in 0..section.len() {
            let poly = section.polygon(k);
            let value = field.values[section.cells[k] as usize];
            #[cfg(test)]
            scene.values.push(value);
            let t = t_of(value);
            let c = colouring.shade(colouring.quantized(t));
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
            if colouring.contours {
                bands_per_cell.push(colouring.band(t));
                for j in 0..poly.len() {
                    let a = local(&poly[j]);
                    let b = local(&poly[(j + 1) % poly.len()]);
                    edge_cells
                        .entry(edge_key(a, b))
                        .or_default()
                        .push((k, a, b));
                }
            }
        }
        if colouring.contours {
            // A contour line on each edge shared by two cells whose
            // gradations differ.
            for holders in edge_cells.values() {
                if holders.len() < 2 {
                    continue;
                }
                let bands: std::collections::HashSet<usize> =
                    holders.iter().map(|(k, _, _)| bands_per_cell[*k]).collect();
                if bands.len() > 1 {
                    let (_, a, b) = holders[0];
                    scene.contours.push([a, b]);
                }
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

/// The key of the edge between two scene positions: its endpoints, in a
/// order that does not depend on which cell holds it (#328).
fn edge_key(a: [f32; 3], b: [f32; 3]) -> [i64; 6] {
    let q = |p: [f32; 3]| {
        [
            (p[0] as f64 * 1e6).round() as i64,
            (p[1] as f64 * 1e6).round() as i64,
            (p[2] as f64 * 1e6).round() as i64,
        ]
    };
    let (a, b) = (q(a), q(b));
    if a <= b {
        [a[0], a[1], a[2], b[0], b[1], b[2]]
    } else {
        [b[0], b[1], b[2], a[0], a[1], a[2]]
    }
}

/// The scene's contour lines (#328), projected as the triangles are: the
/// positions of their endpoints, in pairs.
pub(super) fn project_contours(
    scene: &Scene,
    rect: Rect,
    orientation: (f64, f64, f64),
    zoom: f32,
    pan: egui::Vec2,
) -> Vec<[egui::Pos2; 2]> {
    let camera = Projection::new(rect, orientation, zoom, pan);
    scene
        .contours
        .iter()
        .map(|[a, b]| [camera.screen(a), camera.screen(b)])
        .collect()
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
    /// How the bar is coloured and labelled (#328, #329).
    pub(super) colouring: Colouring,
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
    contours: &[[egui::Pos2; 2]],
) -> Option<Rect> {
    painter.rect_filled(rect, 0, Color32::from_gray(24));
    painter.add(egui::Shape::mesh(mesh));
    // The contour lines (#328), over the slices they separate.
    for [a, b] in contours {
        painter.line_segment([*a, *b], egui::Stroke::new(1.0, Color32::from_gray(70)));
    }
    let bounds = color_bar(painter, rect, legend);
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
    /// How the scene is coloured and the legend labelled (#328, #329).
    pub(super) colouring: Colouring,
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
            colouring: self.colouring,
        };
        let scene = build_scene(
            &self.mesh,
            &sections,
            self.range.clone(),
            field,
            self.boundary,
            key,
            &self.colouring,
        );
        let (orientation, zoom, pan) = self.camera;
        let mesh = project(&scene, rect, orientation, zoom, pan);
        let contours = project_contours(&scene, rect, orientation, zoom, pan);
        paint_picture(
            painter,
            rect,
            Arc::new(mesh),
            &self.legend,
            Some(time),
            scene.boundary_thinned,
            &contours,
        );
    }
}

/// The colour legend, top left of the view: the compass holds the top right
/// (#131). Returns its bounds (bar and labels), if it fits.
pub(super) fn color_bar(painter: &egui::Painter, rect: Rect, legend: &Legend) -> Option<Rect> {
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
    let colouring = &legend.colouring;
    let range = legend.range;
    let mut mesh = egui::Mesh::default();
    if colouring.levels {
        // Discrete gradations of the range (#328): one flat band each.
        let bands = (colouring.max_labels as usize).clamp(2, 64);
        for b in 0..bands {
            let y0 = bar.bottom() - bar.height() * (b as f64 / bands as f64) as f32;
            let y1 = bar.bottom() - bar.height() * ((b + 1) as f64 / bands as f64) as f32;
            let c = colouring.shade(colouring.band_center(b));
            let base = mesh.vertices.len() as u32;
            mesh.colored_vertex(pos2(bar.left(), y0), c);
            mesh.colored_vertex(pos2(bar.right(), y0), c);
            mesh.colored_vertex(pos2(bar.right(), y1), c);
            mesh.colored_vertex(pos2(bar.left(), y1), c);
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
    } else {
        const STEPS: usize = 32;
        for s in 0..=STEPS {
            let t = s as f64 / STEPS as f64;
            let y = bar.bottom() - bar.height() * t as f32;
            let c = colouring.shade(t);
            mesh.colored_vertex(pos2(bar.left(), y), c);
            mesh.colored_vertex(pos2(bar.right(), y), c);
            if s > 0 {
                let i = (2 * s) as u32;
                mesh.add_triangle(i - 2, i - 1, i);
                mesh.add_triangle(i - 1, i + 1, i);
            }
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    let font = egui::FontId::proportional(12.0);
    let mut bounds = bar;
    bounds = bounds.union(painter.text(
        bar.left_top() - vec2(0.0, 6.0),
        egui::Align2::LEFT_BOTTOM,
        &legend.title,
        font.clone(),
        Color32::WHITE,
    ));
    // The labels (#328, #329): as many as fit the bar's height at the
    // setting's pixel spacing, never more than Max labels; the gradation
    // boundaries in Levels mode, else evenly spaced values.
    for t in colouring.label_ts(bar.height()) {
        let y = bar.bottom() - bar.height() * t as f32;
        bounds = bounds.union(painter.text(
            pos2(bar.right() + 4.0, y),
            egui::Align2::LEFT_CENTER,
            colouring.format_label(range, t),
            font.clone(),
            Color32::WHITE,
        ));
    }
    bounds = bounds.union(painter.text(
        bar.left_bottom() + vec2(0.0, 6.0),
        egui::Align2::LEFT_TOP,
        &legend.label,
        font,
        Color32::LIGHT_GRAY,
    ));
    Some(bounds)
}
