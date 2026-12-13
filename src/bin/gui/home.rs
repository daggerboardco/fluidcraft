use super::*;

/// The New case dialog's fields, by accessible name.
pub(super) const MODEL_FIELD: &str = "Model (optional)";
pub(super) const CHOOSE_MODEL: &str = "Choose model…";
pub(super) const NAME_FIELD: &str = "Name";
pub(super) const LOCATION_FIELD: &str = "Location";
/// The name a new study starts with.
pub(super) const DEFAULT_STUDY_NAME: &str = "Study 1";
/// The New case dialog's model, name and location, as last checked.
pub(super) type PendingKey = (String, String, String);
/// Open Recent on a folder that is not a study's Case folder.
pub(super) const NOT_A_STUDY: &str = "This folder is not the Case folder of a design study, so it was not opened. Open the study's document, or start a new case with File → New.";

/// A study accepted in the New case dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct NewStudy {
    /// A STEP or STL file to import into Design 1; empty for none.
    pub(super) model: String,
    pub(super) name: String,
    pub(super) location: String,
    /// The built-in template it starts from (its place in
    /// `fluidcraft::template::built_in`); None for a new case.
    pub(super) template: Option<usize>,
}
/// The New case dialog's location as an absolute path: a relative one
/// is taken from the current folder, as it was checked, so the study is
/// made where the check looked even if the current folder changes.
fn absolute_location(location: &str) -> String {
    std::path::absolute(location)
        .ok()
        .and_then(|p| p.to_str().map(str::to_owned))
        .unwrap_or_else(|| location.to_owned())
}
impl NewStudy {
    /// The Case folder of its first Scenario.
    pub(super) fn case_folder(&self) -> std::path::PathBuf {
        fluidcraft::study::first_case_folder(std::path::Path::new(&self.location), &self.name)
    }
}

/// What the 3D view shows on a Setup branch (#132).
pub(super) enum ViewSurface<'a> {
    /// The STEP model's faces, shaded from the face cache as Geometry
    /// draws them.
    Faces(std::sync::Arc<Vec<fluidcraft::step_faces::FaceGroup>>),
    /// A surface drawn as a wireframe: an STL model, or the generated
    /// surface.
    Wireframe {
        mesh: &'a fluidcraft::geometry::StlMesh,
        generated: bool,
        /// An STL model of several shells (#40): each triangle's shell
        /// and whether each shell is shown. None draws every triangle.
        shells: Option<(&'a [usize], Vec<bool>)>,
    },
    /// Nothing is drawn: the sentence the view shows and its description
    /// starts with.
    Said(String),
}

/// Said when the bodies of a model are now read from its file and the hidden
/// bodies saved with the earlier numbering are shown again (#39).
pub(super) const BODIES_RENUMBERED: &str = "The model's bodies are now read from its file, so touching bodies are separate pieces and are numbered differently. Bodies hidden before are shown again, and their materials and initial conditions were cleared: set them again, or Undo to put them back.";
/// Said when a kept face-tagged preview is not used because the model
/// file has changed in place since it was made.
pub(super) const MODEL_FILE_CHANGED: &str =
    "The model file has changed since its preview was kept, so it is previewed again.";
// Exact retained bytes are a collision-free content fingerprint. Both converter
// invocations consume the private read-only snapshot, never reopen the original.
pub(super) struct PreviewSource {
    original: String,
    scale: u32,
    bytes: std::sync::Arc<[u8]>,
    fresh: bool,
    checked: std::time::Instant,
    check: Option<std::sync::mpsc::Receiver<bool>>,
    checker: Option<PreviewReader>,
    pub(super) staged: std::path::PathBuf,
    successful: bool,
}
impl Drop for PreviewSource {
    fn drop(&mut self) {
        drop(self.checker.take());
        if self.successful {
            if let Some(root) = self.staged.parent() {
                let _ = std::fs::remove_dir_all(root);
            }
        }
    }
}
pub(super) struct PreviewReader(pub(super) Option<std::thread::JoinHandle<()>>);
impl Drop for PreviewReader {
    fn drop(&mut self) {
        if let Some(reader) = self.0.take() {
            let _ = reader.join();
        }
    }
}
// Parse a private bounded copy: metadata on a mutable path is not a read bound.
// `scale` multiplies coordinates: a converted STEP preview is already in
// metres (1.0); an imported STL is in its model units.
fn read_display_surface(
    path: &std::path::Path,
    scale: f32,
    faces: bool,
) -> anyhow::Result<ReadSurface> {
    read_display_surface_within(
        path,
        scale,
        faces,
        fluidcraft::step_faces::PREVIEW_TRIANGLE_LIMIT,
    )
}
// A STEP model's face file is read up to the import's own limits, so every
// model it accepts lists its faces; past `drawn` triangles only the drawing
// is left out. An STL keeps the 32 MiB, 100000-triangle preview limit.
pub(super) fn read_display_surface_within(
    path: &std::path::Path,
    scale: f32,
    faces: bool,
    drawn: usize,
) -> anyhow::Result<ReadSurface> {
    use std::io::Read;
    let (limit, triangles) = if faces {
        (
            fluidcraft::step_faces::FACE_FILE_LIMIT,
            fluidcraft::step_faces::TRIANGLE_LIMIT,
        )
    } else {
        (32 * 1024 * 1024, 100_000)
    };
    let file = std::fs::File::open(path)?;
    anyhow::ensure!(
        file.metadata()?.is_file(),
        "display STL must be a regular file"
    );
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(
        bytes.len() as u64 <= limit,
        "display STL exceeds the {} MiB limit",
        limit >> 20
    );
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    // The app's own working folder, not a test folder (see clippy.toml).
    #[allow(clippy::disallowed_methods)]
    let root = std::env::temp_dir().join(format!(
        "fluidcraft-display-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&root)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let copy = root.join("surface.stl");
    std::fs::write(&copy, bytes)?;
    let bytes = std::fs::read(&copy)?;
    let surface = fluidcraft::geometry::parse_surface(&bytes, scale)?;
    anyhow::ensure!(
        !surface.mesh.triangles.is_empty() && surface.mesh.triangles.len() <= triangles,
        "preview supports 1–{triangles} triangles"
    );
    let drawn = surface.mesh.triangles.len() <= drawn;
    // A STEP preview is the converter's face-tagged surface: one solid per face.
    let faces = faces
        .then(|| std::str::from_utf8(&bytes).ok())
        .flatten()
        .and_then(|text| fluidcraft::internal_flow::FluidRegion::parse(text).ok())
        .map(|tagged| {
            let faces = fluidcraft::step_faces::faces_of(&tagged);
            let named = fluidcraft::step_faces::bodies_from_names(&tagged);
            StepFaces {
                summaries: faces.iter().map(|f| f.summary()).collect(),
                guess: fluidcraft::step_faces::guess_names(&faces),
                bodies_from_file: named.is_some(),
                bodies: named.unwrap_or_else(|| fluidcraft::step_faces::bodies_of(&faces)),
                faces: std::sync::Arc::new(faces),
            }
        });
    let tagged = faces.as_ref().map(|_| std::sync::Arc::from(bytes));
    Ok(ReadSurface {
        surface,
        faces,
        drawn,
        tagged,
        record: None,
        stale: false,
    })
}
/// A STEP model's face-tagged preview as the document keeps it (#147):
/// the converter's surface and which source it was made from.
#[derive(Clone, PartialEq)]
pub(super) struct StoredPreview {
    pub(super) record: fluidcraft::geometry_preview::Record,
    pub(super) bytes: std::sync::Arc<[u8]>,
}
/// A read preview: the surface and, for a STEP model, its faces.
pub(super) struct ReadSurface {
    pub(super) surface: fluidcraft::geometry::Surface,
    pub(super) faces: Option<StepFaces>,
    /// Small enough to draw in the viewport.
    pub(super) drawn: bool,
    /// A STEP model's face-tagged surface as read, kept in the document.
    pub(super) tagged: Option<std::sync::Arc<[u8]>>,
    /// The record of `tagged`: which source bytes it was made from. Worked
    /// out by the reader, off the UI thread, as it hashes the source.
    pub(super) record: Option<fluidcraft::geometry_preview::Record>,
    /// A kept preview was read for a source it was not made from (the
    /// model file changed in place since): it must not be shown.
    pub(super) stale: bool,
}
/// The faces of a previewed STEP model, what the Geometry stage lists of
/// each, and the converter-independent first guess at their names.
#[derive(Clone)]
pub(super) struct StepFaces {
    pub(super) faces: std::sync::Arc<Vec<fluidcraft::step_faces::FaceGroup>>,
    pub(super) summaries: Vec<fluidcraft::step_faces::FaceSummary>,
    pub(super) guess: Vec<String>,
    /// The body of each face (#147): from the converter's bodies when the
    /// face-tagged preview names them (#39), else faces that touch are one
    /// body.
    pub(super) bodies: Vec<usize>,
    /// Whether `bodies` came from the file's bodies (#39).
    pub(super) bodies_from_file: bool,
}
// Fixed-memory exact comparison detects same-size, same-mtime replacement.
// A file of another size differs without reading it (#41: Undo of Import
// geometry compares on the UI thread).
pub(super) fn source_matches(path: &str, expected: &[u8]) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    if file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() != expected.len() as u64)
    {
        return false;
    }
    let mut buffer = [0_u8; 64 * 1024];
    for chunk in expected.chunks(buffer.len()) {
        if file.read_exact(&mut buffer[..chunk.len()]).is_err() || buffer[..chunk.len()] != *chunk {
            return false;
        }
    }
    matches!(file.read(&mut buffer[..1]), Ok(0))
}
impl Workspace {
    // One action-time barrier, never a render path. Creation still consumes the
    // immutable snapshot whose geometry was displayed, not the mutable source.
    pub(super) fn preview_current_at_dispatch(&mut self) -> bool {
        let fresh = self.preview_ready()
            && self
                .preview_source
                .as_ref()
                .is_some_and(|source| source_matches(&source.original, &source.bytes));
        if !fresh {
            if let Some(source) = &mut self.preview_source {
                source.fresh = false;
            }
            self.preview_mesh = None;
            self.stl_shells.clear();
        }
        fresh
    }
    /// The bytes last read from the current model file, if its preview
    /// snapshot is of it.
    pub(super) fn preview_source_bytes(&self) -> Option<std::sync::Arc<[u8]>> {
        self.preview_source
            .as_ref()
            .filter(|source| source.original == self.geometry)
            .map(|source| source.bytes.clone())
    }
    /// The model file was found to hold other bytes than its preview's
    /// snapshot (changed in place since it was read).
    pub(super) fn preview_source_changed(&self) -> bool {
        self.preview_source
            .as_ref()
            .is_some_and(|s| s.original == self.geometry && !s.fresh)
    }
    pub(super) fn preview_ready(&self) -> bool {
        self.preview_mesh.is_some()
            && self.preview_source.as_ref().is_some_and(|s| {
                s.original == self.geometry && s.scale == self.scale.to_bits() && s.fresh
            })
    }
    pub(super) fn refresh_preview(&mut self) {
        if let Some(source) = &mut self.preview_source {
            if let Some(check) = &source.check {
                match check.try_recv() {
                    Ok(fresh) => {
                        source.fresh &= fresh;
                        source.check = None;
                        drop(source.checker.take());
                        source.checked = std::time::Instant::now();
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        source.fresh = false;
                        source.check = None;
                        drop(source.checker.take());
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                }
            }
            // One owned exact-content comparison at most twice per second.
            // Metadata never constitutes proof of unchanged content.
            if source.fresh
                && source.check.is_none()
                && source.checked.elapsed() >= std::time::Duration::from_millis(500)
                && !self.closing
            {
                let original = source.original.clone();
                let bytes = source.bytes.clone();
                let (send, receive) = std::sync::mpsc::channel();
                match std::thread::Builder::new()
                    .name("preview-source-check".into())
                    .spawn(move || {
                        let _ = send.send(source_matches(&original, &bytes));
                    }) {
                    Ok(worker) => {
                        source.check = Some(receive);
                        source.checker = Some(PreviewReader(Some(worker)));
                    }
                    Err(_) => source.fresh = false,
                }
            }
        }
        if self.preview_mesh.is_some() && !self.preview_ready() {
            self.preview_mesh = None;
            self.stl_shells.clear();
            self.status = "Source or scale changed — preview again before creation".into();
        }
    }
    /// Why the previewed model is not drawn: too many triangles.
    pub(super) fn preview_left_out(&self) -> Option<String> {
        let mesh = self.preview_mesh.as_ref()?;
        (self.stage != super::RESULTS && self.preview_ready() && !self.preview_drawn).then(|| {
            format!(
                "3D preview left out: the model has {} triangles, more than {}. Its faces are listed and can be named.",
                mesh.triangles.len(),
                fluidcraft::step_faces::PREVIEW_TRIANGLE_LIMIT
            )
        })
    }
    /// What the 3D view shows on a Setup branch (#132). With a model
    /// imported, the model on every branch once its preview is current
    /// (shaded faces for a STEP model, as Geometry draws them, else its
    /// wireframe), so it keeps its size and place whichever branch is
    /// selected; on Mesh, a generated surface loaded for the current model
    /// and scale instead. Otherwise the sentence that says why nothing is
    /// drawn. With no model, the generated surface (the flow box of
    /// External flow) or the hint to import geometry.
    pub(super) fn view_surface(&self) -> ViewSurface<'_> {
        if self.geometry.trim().is_empty() {
            return match &self.mesh {
                Some(mesh) => ViewSurface::Wireframe {
                    mesh,
                    generated: true,
                    shells: None,
                },
                None => ViewSurface::Said(super::NO_GEOMETRY_HINT.into()),
            };
        }
        if self.selected_branch() == super::study_tree::Branch::Mesh {
            if let Some(mesh) = self.mesh.as_ref().filter(|_| self.generated_current()) {
                return ViewSurface::Wireframe {
                    mesh,
                    generated: true,
                    shells: None,
                };
            }
        }
        let Some(mesh) = self.preview_mesh.as_ref().filter(|_| self.preview_ready()) else {
            return ViewSurface::Said(self.model_not_ready().into());
        };
        if let Some(reason) = self.preview_left_out() {
            return ViewSurface::Said(reason);
        }
        // A hidden body (#107) is not drawn on any branch. On Boundary
        // conditions (#150) a STEP model keeps its faces, all hidden, so
        // picking keeps working; the view says the model is hidden.
        let picking = self.selected_branch() == super::study_tree::Branch::BoundaryConditions;
        match &self.step_faces {
            Some(faces) if picking || !self.body_hidden() => {
                ViewSurface::Faces(faces.faces.clone())
            }
            _ if self.body_hidden() => ViewSurface::Said(super::MODEL_HIDDEN.into()),
            _ => ViewSurface::Wireframe {
                mesh,
                generated: false,
                shells: self.shells_shown(),
            },
        }
    }
    /// Each STL shell's visibility, when the model has several (#40).
    fn shells_shown(&self) -> Option<(&[usize], Vec<bool>)> {
        use fluidcraft::geometry_tree::Key;
        let count = fluidcraft::step_faces::body_count(&self.stl_shells);
        (count > 1 && self.step_faces.is_none()).then(|| {
            let shown = (1..=count as u32)
                .map(|n| self.piece_visible(&Key::Part(n)))
                .collect();
            (self.stl_shells.as_slice(), shown)
        })
    }
    /// Whether the imported model's body is hidden in the tree (#107).
    pub(super) fn body_hidden(&self) -> bool {
        use fluidcraft::geometry_tree::Key;
        match self.body_count() {
            n if n > 1 => (1..=n as u32).all(|b| !self.piece_visible(&Key::Part(b))),
            _ => !self.piece_visible(&Key::Body),
        }
    }
    /// Why the imported model has no current preview: it is being read,
    /// its last preview failed, or it is not previewed (for example since
    /// its scale changed).
    fn model_not_ready(&self) -> &'static str {
        if self.preview_file.is_some() || (self.preview_read.is_some() && self.reading_preview) {
            super::MODEL_LOADING
        } else if self.preview_failed.as_ref()
            == Some(&(self.geometry.clone(), self.scale.to_bits()))
        {
            super::toolbar::PREVIEW_FAILED
        } else {
            super::MODEL_NOT_PREVIEWED
        }
    }
    /// Whether the loaded generated surface was loaded while the current
    /// model and scale were set. This is the load time tag (see
    /// `mesh_for`): the case does not record what it was generated from.
    fn generated_current(&self) -> bool {
        self.mesh_for.as_ref() == Some(&(self.geometry.clone(), self.scale.to_bits()))
    }
    /// The surface the 3D view draws, if any (see [`Self::view_surface`]).
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn display_mesh(&self) -> Option<&fluidcraft::geometry::StlMesh> {
        match self.view_surface() {
            ViewSurface::Faces(_) => self.preview_mesh.as_ref(),
            ViewSurface::Wireframe { mesh, .. } => Some(mesh),
            ViewSurface::Said(_) => None,
        }
    }
    pub(super) fn preview_geometry(&mut self) {
        let Some((kind, root, staged)) = self.stage_source() else {
            return;
        };
        if kind == fluidcraft::geometry::SourceKind::Stl {
            // An STL needs no conversion: read the snapshot in model units.
            self.status = "Reading imported geometry…".into();
            self.read_surface_background(staged, true, self.scale, None);
            return;
        }
        // A STEP model is split into its faces, which the user names.
        let out = root.join("faces.stl");
        self.start(Command::Geometry {
            command: fluidcraft::cli::GeometryCommand::Faces {
                input: staged,
                out: out.clone(),
                solidcraft: self.converter.clone(),
            },
        });
        if self.job.is_some() || self.documents.persisting() {
            self.preview_file = Some(out);
        }
    }
    /// Show a STEP model from its face-tagged preview `stored`, kept in the
    /// document or from its last preview, with no tool run (#147): at the
    /// current scale, so a change of the model's unit needs no converter.
    /// Only for the bytes it was made from: the reader checks the file's
    /// bytes as copied now against its record, and a model file changed in
    /// place since is previewed again instead (review of #147, round 2).
    /// A model that is not STEP is previewed as usual.
    pub(super) fn restore_preview(&mut self, stored: StoredPreview) {
        let Some((kind, root, _)) = self.stage_source() else {
            return;
        };
        if kind != fluidcraft::geometry::SourceKind::Step {
            self.status = "Reading imported geometry…".into();
            let staged = self.preview_source.as_ref().map(|s| s.staged.clone());
            if let Some(staged) = staged {
                self.read_surface_background(staged, true, self.scale, None);
            }
            return;
        }
        let path = root.join("faces.stl");
        if let Err(error) = std::fs::write(&path, &stored.bytes) {
            self.status = format!("Cannot read the stored preview: {error}");
            return;
        }
        self.status = "Reading imported geometry…".into();
        self.read_surface_background(path, true, self.scale, Some(stored.record.source));
    }
    /// Copy the model into a private read-only snapshot for its preview and
    /// case creation: its kind, the snapshot's folder and the snapshot.
    fn stage_source(
        &mut self,
    ) -> Option<(
        fluidcraft::geometry::SourceKind,
        std::path::PathBuf,
        std::path::PathBuf,
    )> {
        if !self.case_editable() {
            return None;
        }
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        // The app's own working folder, not a test folder (see clippy.toml).
        #[allow(clippy::disallowed_methods)]
        let root = std::env::temp_dir().join(format!(
            "fluidcraft-preview-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        self.preview_failed = None;
        let kind = match fluidcraft::geometry::SourceKind::of(std::path::Path::new(&self.geometry))
        {
            Ok(kind) => kind,
            Err(error) => {
                self.preview_failed = Some((self.geometry.clone(), self.scale.to_bits()));
                self.status = format!("Cannot import: {error}");
                return None;
            }
        };
        // Case creation reads this snapshot; its extension says how.
        let staged = root.join(match kind {
            fluidcraft::geometry::SourceKind::Step => "source.step",
            fluidcraft::geometry::SourceKind::Stl => "source.stl",
        });
        let result = (|| -> anyhow::Result<Vec<u8>> {
            builder.create(&root)?;
            let bytes = std::fs::read(&self.geometry)?;
            std::fs::write(&staged, &bytes)?;
            let mut permissions = std::fs::metadata(&staged)?.permissions();
            permissions.set_readonly(true);
            std::fs::set_permissions(&staged, permissions)?;
            Ok(bytes)
        })();
        let bytes = match result {
            Ok(bytes) => bytes,
            Err(error) => {
                self.status = format!(
                    "Cannot copy the geometry for its preview: {error}; retained {}",
                    root.display()
                );
                return None;
            }
        };
        self.preview_mesh = None;
        self.stl_shells.clear();
        self.regions = None;
        self.step_faces = None;
        self.preview_store = None;
        self.source_digest = None;
        self.preview_source = Some(PreviewSource {
            original: self.geometry.clone(),
            scale: self.scale.to_bits(),
            bytes: bytes.into(),
            fresh: true,
            checked: std::time::Instant::now(),
            check: None,
            checker: None,
            staged: staged.clone(),
            successful: false,
        });
        Some((kind, root, staged))
    }
    pub(super) fn finish_preview(&mut self, success: bool) {
        let Some(path) = self.preview_file.take() else {
            return;
        };
        if !success {
            // Name the file only when it exists: a failure before the faces
            // were written leaves the staging folder with the model's copy
            // only, and pointing at a file that is not there misleads (#173).
            let shown = if path.exists() {
                path.display().to_string()
            } else {
                format!(
                    "{} (the model's copy; no faces were written)",
                    path.parent().unwrap_or(path.as_path()).display()
                )
            };
            self.detail = format!("Preview staging retained for inspection: {shown}");
            return;
        }
        // The face-tagged surface is in model units, as an imported STL.
        self.read_surface_background(path, true, self.scale, None);
    }
    /// Read the surface at `path` on a worker. For a preview, the worker
    /// checks the model file still holds the snapshot's bytes and works out
    /// the face-tagged preview's record from them; `kept` is the source
    /// digest of a kept preview being shown again, which must be the
    /// snapshot's (else the read is `stale`).
    pub(super) fn read_surface_background(
        &mut self,
        path: std::path::PathBuf,
        preview: bool,
        scale: f32,
        kept: Option<String>,
    ) {
        let step = fluidcraft::geometry::SourceKind::of(std::path::Path::new(&self.geometry))
            .is_ok_and(|kind| kind == fluidcraft::geometry::SourceKind::Step);
        let source = if preview {
            self.preview_source
                .as_ref()
                .map(|s| (s.original.clone(), s.bytes.clone()))
        } else {
            None
        };
        // A kept preview being put back (#41): a failed read drops it.
        self.restoring_preview = preview && kept.is_some();
        let (send, receive) = std::sync::mpsc::channel();
        match std::thread::Builder::new()
            .name("surface-preview-reader".into())
            .spawn(move || {
                let result = (|| -> anyhow::Result<_> {
                    let path = if preview {
                        path
                    } else {
                        let mut paths = std::fs::read_dir(path)?
                            .filter_map(Result::ok)
                            .map(|e| e.path())
                            .filter(|p| p.extension().is_some_and(|e| e == "stl"));
                        let path = paths
                            .next()
                            .ok_or_else(|| anyhow::anyhow!("expected one generated STL surface"))?;
                        anyhow::ensure!(
                            paths.next().is_none(),
                            "expected one generated STL surface"
                        );
                        path
                    };
                    let mut read = read_display_surface(&path, scale, preview && step)?;
                    if let Some((original, bytes)) = source {
                        anyhow::ensure!(
                            source_matches(&original, &bytes),
                            "Source changed — preview again"
                        );
                        if read.tagged.is_some() || kept.is_some() {
                            let source = fluidcraft::geometry_preview::digest(&bytes);
                            read.stale = kept.is_some_and(|kept| kept != source);
                            read.record = read.tagged.as_ref().map(|tagged| {
                                fluidcraft::geometry_preview::Record {
                                    source,
                                    preview: fluidcraft::geometry_preview::digest(tagged),
                                }
                            });
                        }
                    } else if kept.is_some() {
                        // No snapshot to check a kept preview against.
                        read.stale = true;
                    }
                    Ok(read)
                })()
                .map_err(|e| format!("{e}; staging retained"));
                let _ = send.send(result);
            }) {
            Ok(reader) => {
                self.reading_preview = preview;
                self.preview_reader = Some(PreviewReader(Some(reader)));
                self.preview_read = Some(receive);
            }
            Err(error) => self.detail = format!("Surface reader unavailable: {error}"),
        }
    }
    pub(super) fn poll_preview(&mut self) {
        let Some(receiver) = &self.preview_read else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Preview reader disconnected; staging retained".into()),
        };
        self.preview_read = None;
        drop(self.preview_reader.take());
        let restoring = std::mem::take(&mut self.restoring_preview);
        match result {
            Ok(read) if !self.reading_preview => {
                self.mesh = Some(read.surface.mesh);
                self.mesh_for = Some((self.geometry.clone(), self.scale.to_bits()));
                // Framed and announced only when the view shows it; with a
                // model imported, only Mesh does (#132).
                if matches!(
                    self.view_surface(),
                    ViewSurface::Wireframe {
                        generated: true,
                        ..
                    }
                ) {
                    self.fit();
                    self.status = "Generated surface loaded (not a volume mesh)".into();
                } else {
                    self.status =
                        "Generated surface read (not a volume mesh): select Mesh to see it.".into();
                }
            }
            Ok(read) if read.stale => {
                // The kept preview is of bytes the model file no longer
                // holds: never shown or kept as the new file's. The model
                // is previewed again, as one never previewed is.
                self.preview_store = None;
                self.opened_preview = None;
                self.source_digest = None;
                self.preview_geometry();
                self.status = format!("{MODEL_FILE_CHANGED} {}", self.status);
            }
            Ok(ReadSurface {
                mut surface,
                faces,
                drawn,
                tagged,
                record,
                ..
            }) => {
                let step =
                    fluidcraft::geometry::SourceKind::of(std::path::Path::new(&self.geometry))
                        .is_ok_and(|kind| kind == fluidcraft::geometry::SourceKind::Step);
                // An STL's shells are its pieces (#40).
                self.stl_shells = if step {
                    Vec::new()
                } else {
                    fluidcraft::geometry::pieces(&surface.mesh)
                };
                self.preview_mesh = Some(surface.mesh);
                if !step {
                    // An STL of several shells: an older document's whole
                    // model keys become each shell's, as a STEP model's do.
                    self.migrate_body_keys();
                }
                self.preview_drawn = drawn;
                if let Some(source) = &mut self.preview_source {
                    source.successful = true;
                }
                if self.opened_view_of.take().as_ref() != Some(&self.geometry) {
                    self.fit();
                }
                match faces.filter(|_| step) {
                    Some(faces) => {
                        // Names kept from the document (or this geometry's
                        // last preview) when they still fit, else the guess.
                        // Each saved name must still describe its face (area
                        // and centre): a changed model gets the guess, and
                        // the status says the saved names were not used.
                        let fits = self.face_names.len() == faces.faces.len()
                            && fluidcraft::step_faces::fingerprints_match(
                                &self.face_fingerprints,
                                &faces.summaries,
                            );
                        let replaced = !fits && !self.face_names.is_empty();
                        if !fits {
                            self.face_names = faces.guess.clone();
                        }
                        self.face_fingerprints =
                            faces.summaries.iter().map(|f| f.fingerprint()).collect();
                        let count = faces.faces.len();
                        // Bodies now read from the file (#39) may be numbered
                        // otherwise than the touching-faces bodies a hidden set,
                        // materials and initial conditions were saved with:
                        // never re-mapped; shown again and cleared, with a note.
                        if faces.bodies_from_file && !self.bodies_from_file {
                            let before = fluidcraft::step_faces::bodies_of(&faces.faces);
                            if before != faces.bodies {
                                let part = |key: &str| {
                                    matches!(
                                        fluidcraft::geometry_tree::Key::parse(key),
                                        Some(fluidcraft::geometry_tree::Key::Part(_))
                                    )
                                };
                                let hidden = self.geometry_tree.hidden.show_all_parts();
                                // Materials and initial conditions are setup:
                                // cleared by one command, so Undo puts them
                                // back (ADR 0015), whenever the preview comes.
                                let mut materials = self.materials.clone();
                                let mut initial = self.initial_conditions.clone();
                                let cleared =
                                    [materials.unassign_where(part), initial.forget_where(part)];
                                if cleared.contains(&true) {
                                    use super::commands::Change;
                                    self.execute(
                                        super::commands::CLEAR_RENUMBERED_BODIES,
                                        Change::Several(vec![
                                            Change::Materials(Box::new(materials)),
                                            Change::Initial(Box::new(initial)),
                                        ]),
                                    );
                                }
                                if hidden || cleared.contains(&true) {
                                    self.body_note = Some(BODIES_RENUMBERED.into());
                                }
                            }
                            self.bodies_from_file = true;
                        }
                        // Body names (#165) follow their bodies across a
                        // re-read: each saved name's body is matched by its
                        // faces' fingerprints, as face names are. A body
                        // that no longer matches falls back to "Body N",
                        // and Messages says which names were dropped.
                        let fingerprints = fluidcraft::step_faces::per_body_fingerprints(
                            &faces.summaries,
                            &faces.bodies,
                        );
                        self.step_faces = Some(faces);
                        let dropped = self.rematch_body_names(&fingerprints);
                        self.body_fingerprints = fingerprints;
                        if !dropped.is_empty() {
                            let note = format!(
                                "Body names {} no longer match the model, so those bodies show their default names again.",
                                dropped.join(", ")
                            );
                            self.body_note = Some(match self.body_note.take() {
                                Some(previous) => format!("{previous} {note}"),
                                None => note,
                            });
                        }
                        // An older document's hidden model is every body,
                        // and so are its material (#149) and starting values.
                        self.migrate_body_keys();
                        // Kept in the document with the source it shows:
                        // the snapshot read from the model file.
                        // The record was worked out by the reader.
                        self.preview_store = tagged
                            .zip(record)
                            .map(|(bytes, record)| StoredPreview { record, bytes });
                        self.source_digest = self
                            .preview_store
                            .as_ref()
                            .zip(self.preview_source.as_ref())
                            .map(|(stored, source)| {
                                (source.original.clone(), stored.record.source.clone())
                            });
                        self.face_selection.clear();
                        // Redo of the Import geometry that brought this
                        // model shows it from this preview.
                        self.settle_import();
                        let regions = self.face_regions();
                        self.domain.import_regions(&regions);
                        self.status = format!(
                            "{}Geometry imported with {count} faces named {} — check the names and verify dimensions",
                            if replaced {
                                "The saved face names do not match this model's faces, so they were guessed again. "
                            } else {
                                ""
                            },
                            regions.join(", ")
                        );
                        self.regions = Some(regions);
                    }
                    None => {
                        // A STEP model whose faces could not be told apart
                        // is one surface; its solid name is the converter's.
                        self.step_faces = None;
                        self.preview_store = None;
                        if step {
                            surface.regions.clear();
                        }
                        self.domain.import_regions(&surface.regions);
                        self.status = if surface.regions.is_empty() {
                            "Geometry imported as one surface with no named regions — verify dimensions"
                                .into()
                        } else {
                            format!(
                                "Geometry imported with regions {} — verify dimensions",
                                surface.regions.join(", ")
                            )
                        };
                        self.regions = Some(surface.regions);
                    }
                }
                // Put back from the copy kept when it was replaced: said with
                // what was read, so the reading does not hide it.
                if self.model_is_kept_copy() {
                    self.status = format!("{} {}", self.status, super::commands::KEPT_COPY_USED);
                }
                if let Some(note) = self.body_note.take() {
                    self.status = format!("{} {note}", self.status.trim_end());
                }
                // A fluid region that looks like a solid part is hinted, not
                // blocked (#297): Internal flow would mesh its interior.
                self.hint_solid_part();
                self.say_after_preview();
                self.refresh_preview();
                self.settle_import_setup();
                self.keep_fluid_point_with_model();
            }
            Err(error) => {
                if self.reading_preview {
                    self.preview_failed = Some((self.geometry.clone(), self.scale.to_bits()));
                }
                // A kept preview that could not be put back (the model file
                // changed again during the read) is not kept for a file it
                // no longer matches (#41).
                if self.reading_preview && restoring {
                    self.preview_store = None;
                    self.opened_preview = None;
                    self.source_digest = None;
                }
                self.detail = format!("Preview unavailable: {error}");
                self.status = if self.reading_preview {
                    "Preview unavailable — see Diagnostics"
                } else {
                    "Generated surface unavailable — see Diagnostics"
                }
                .into();
                if self.reading_preview {
                    self.say_after_preview();
                }
            }
        }
    }

    /// A model's first preview says, after what it read, where a new
    /// study's Unit system came from or that the model's size changed
    /// (#173), so the converter's progress does not hide it.
    pub(super) fn say_after_preview(&mut self) {
        if let Some((model, said)) = self.after_preview.take() {
            if model == self.geometry {
                let stop = if self.status.ends_with(['.', '…']) {
                    ""
                } else {
                    "."
                };
                self.status = format!("{}{stop} {said}", self.status);
            }
        }
    }

    pub(super) fn choose_home(&mut self, action: HomeAction, ctx: &egui::Context) {
        if !self.navigation_enabled() {
            return;
        }
        // Another case replaces the one a recovery snapshot is capturing.
        match action {
            HomeAction::Recent(index) => {
                if let Some(path) = self.recent.get(index).cloned() {
                    if self.documents.recovering() {
                        self.after_recovery(documents::AfterRecovery::Recent(path));
                    } else {
                        self.open_recent(path);
                    }
                }
            }
            HomeAction::Resume => self.navigate(Route::Setup(self.stage)),
            HomeAction::Open => self.request_document_open(ctx),
            HomeAction::Template(index) => self.propose_start(Some(index)),
            HomeAction::Blank => self.propose_start(None),
            HomeAction::Start => self.navigate(Route::Home),
            HomeAction::New => self.navigate(Route::New),
            HomeAction::Templates => self.navigate(Route::Templates),
            HomeAction::Examples => self.navigate(Route::Examples),
            HomeAction::Example(index) => self.open_example_dialog(index, ctx),
        }
    }
    /// Open Recent on a study's Case folder opens that study as Open does:
    /// unsaved changes are asked about first, and the study's own document
    /// (recorded in its Study folder) is opened. A study without a saved
    /// document opens as a fresh document for its Study folder. The open
    /// document is never carried over to another study. Any other folder
    /// is not opened: without a study, Save would make a new one.
    pub(super) fn open_recent(&mut self, path: String) {
        if !std::path::Path::new(&path).is_dir() {
            self.status = "Directory is missing; nothing changed.".into();
            return;
        }
        if fluidcraft::study::Study::of_first_case_folder(std::path::Path::new(&path)).is_none() {
            self.status = NOT_A_STUDY.into();
            return;
        }
        if self.documents.recovering() && self.job.is_none() {
            self.after_recovery(documents::AfterRecovery::Recent(path));
            return;
        }
        if self.job.is_some() || self.documents.busy() {
            self.announce_unavailable("Open Recent");
            return;
        }
        if self
            .documents
            .document
            .as_ref()
            .is_some_and(fluidcraft::document::Document::dirty)
        {
            self.documents.pending = Some(documents::Action::Recent(path));
        } else {
            self.open_recent_study(path);
        }
    }
    /// Open Recent once unsaved changes are settled: the study's recorded
    /// document through Open, else a fresh document for the study.
    pub(super) fn open_recent_study(&mut self, path: String) {
        let Some((study, root)) =
            fluidcraft::study::Study::of_first_case_folder(std::path::Path::new(&path))
        else {
            self.status = NOT_A_STUDY.into();
            return;
        };
        // A document beside the Study folder is followed only when its own
        // record points back to this folder (study_document).
        match fluidcraft::study::study_document(&root) {
            Err(error) => self.documents.error = format!("{error:#}"),
            Ok(Some(document)) => {
                if let Err(error) = self.start_open(document, false) {
                    self.documents.error = format!("{error:#}");
                }
            }
            // No saved document, or it is gone or another study's: nothing
            // of the open document, its setup, model or history goes with
            // the study. Its Case folder is checked as on open.
            Ok(None) => {
                if let Err(error) = fluidcraft::study::check_case_folder(&study.case_folder(&root))
                {
                    self.documents.error = format!("{error:#}");
                    return;
                }
                self.restart_document_view();
                self.fields = Default::default();
                self.geometry_tree = Default::default();
                self.simulations = Default::default();
                // Requests asked for the study being opened still run.
                let queued = std::mem::take(&mut self.documents.after_recovery);
                self.documents = Default::default();
                self.documents.after_recovery = queued;
                self.case.clear();
                self.geometry.clear();
                self.mesh = None;
                self.forget_model_preview();
                self.apply_setup_value(&serde_json::Value::Null, true);
                let name = study.name.clone();
                self.set_case(path, Some((study, root)));
                self.marks = Default::default();
                self.settle_case_files();
                self.detail.clear();
                self.home_page = false;
                self.navigate(Route::Setup(0));
                self.status = format!(
                    "Opened the study {name} as a new document; it has no saved document yet. Save writes it in its Study folder."
                );
            }
        }
    }
    // Opens the New case dialog for built-in template `template` (none: a
    // new case), which asks for an optional model, a name and a location.
    fn propose_start(&mut self, template: Option<usize>) {
        let template = template.filter(|t| *t < fluidcraft::template::built_in().len());
        self.pending_template = template;
        self.pending_blank = template.is_none();
        self.pending_model.clear();
        self.pending_name = DEFAULT_STUDY_NAME.into();
        self.pending_location.clear();
        // A template sets its flow type; a new case starts with the last one
        // used.
        self.pending_internal = match template {
            Some(t) => fluidcraft::template::built_in()[t].internal(),
            None => self.prefs.internal_flow,
        };
    }
    pub(super) fn cancel_selection(&mut self) {
        self.pending_template = None;
        self.pending_blank = false;
        self.pending_model.clear();
        self.pending_name = DEFAULT_STUDY_NAME.into();
        self.pending_location.clear();
        self.finish_selection_prompt();
    }
    pub(super) fn finish_selection_prompt(&mut self) {
        self.confirmation_focus = None;
        self.selection_focus = None;
        self.documents.selection_prompt_focused = false;
        // The model chosen here may have opened the Import geometry dialog:
        // it holds focus, and gives it back to the menu bar when it closes.
        if self.unit_dialog.is_none() {
            self.restore_commands_focus = 2;
        }
    }
    // Why the dialog's study cannot be created: a model that is not a STEP
    // or STL file, a name that cannot be a folder, or a Study folder that
    // already has files. An empty location only keeps Start disabled.
    // The answer is kept until the model, name or location changes, so the
    // dialog does not read the disk every frame; Start checks again.
    pub(super) fn pending_study_problem(&self) -> Option<&'static str> {
        let key: PendingKey = (
            self.pending_model.clone(),
            self.pending_name.clone(),
            self.pending_location.clone(),
        );
        if let Some((cached, problem)) = &*self.pending_problem.borrow() {
            if *cached == key {
                return *problem;
            }
        }
        let problem = self.check_pending_study();
        *self.pending_problem.borrow_mut() = Some((key, problem));
        problem
    }
    /// Forget the kept answer: the next check reads the disk again.
    pub(super) fn recheck_pending_study(&self) {
        self.pending_problem.borrow_mut().take();
    }
    fn check_pending_study(&self) -> Option<&'static str> {
        let model = self.pending_model.trim();
        if !model.is_empty() {
            let path = std::path::Path::new(model);
            if !path.is_file() {
                return Some(
                    "The model file was not found. Choose a STEP or STL file, or leave it empty.",
                );
            }
            if fluidcraft::geometry::SourceKind::of(path).is_err() {
                return Some("The model must be a STEP or STL file.");
            }
        }
        if self.pending_location.trim().is_empty() {
            return fluidcraft::study::name_problem(&self.pending_name);
        }
        fluidcraft::study::new_study_problem(
            std::path::Path::new(self.pending_location.trim()),
            &self.pending_name,
        )
    }
    pub(super) fn selection_ready(&self) -> bool {
        self.case_editable()
            && self.selection_pending()
            && !self.pending_location.trim().is_empty()
            && self.pending_study_problem().is_none()
    }
    pub(super) fn accept_selection(&mut self) {
        // The folder may have changed since the dialog last looked.
        self.recheck_pending_study();
        if !self.selection_ready() {
            return;
        }
        let new = NewStudy {
            model: std::mem::take(&mut self.pending_model).trim().to_owned(),
            name: std::mem::take(&mut self.pending_name).trim().to_owned(),
            location: absolute_location(std::mem::take(&mut self.pending_location).trim()),
            template: self.pending_template,
        };
        // Remember only a flow type chosen in the dialog; a template sets its own.
        if self.pending_template.is_none() && self.prefs.internal_flow != self.pending_internal {
            self.prefs.internal_flow = self.pending_internal;
            self.save_recent();
        }
        self.pending_template = None;
        self.pending_blank = false;
        self.finish_selection_prompt();
        // A recovery snapshot holds the document: the new case starts as one
        // queued step, so its setup and route never show beside the old case.
        if self.documents.recovering() {
            let case = new.case_folder().to_string_lossy().into_owned();
            self.after_recovery(documents::AfterRecovery::Accept(case, new));
            return;
        }
        self.start_new_study(new);
    }
    /// The New case dialog's Start: the Study folder and its first Case
    /// folder are created, the template's setup (or the default setup) is
    /// loaded, and a chosen model is imported into Design 1.
    pub(super) fn start_new_study(&mut self, new: NewStudy) {
        let (study, root) = match fluidcraft::study::Study::create(
            std::path::Path::new(&new.location),
            &new.name,
        ) {
            Ok(created) => created,
            Err(error) => {
                self.status = format!("The study was not created: {error:#}");
                return;
            }
        };
        let case = study.case_folder(&root).to_string_lossy().into_owned();
        self.restart_document_view();
        (self.output.log).remark(&format!("Created the study {}", root.display()));
        self.geometry.clear();
        self.forget_model_preview();
        // A template's setup is as a saved template holds it; a new case
        // has the default setup with the flow type chosen in the dialog.
        match new
            .template
            .and_then(|t| fluidcraft::template::built_in().get(t))
        {
            Some(template) => self.apply_setup_value(&template.setup(), true),
            None => {
                self.apply_setup_value(&serde_json::Value::Null, true);
                self.domain.set_internal(self.pending_internal);
            }
        }
        self.set_case(case, Some((study, root)));
        self.marks = Default::default();
        self.settle_case_files();
        self.mesh = None;
        self.detail.clear();
        self.study_tree = Default::default();
        self.navigate(Route::Setup(0));
        self.status =
            "Set up each branch of the Design study tree, then create the case in Geometry".into();
        if !new.model.is_empty() {
            // A STEP file that states its length unit sets the new study's
            // Unit system (ADR 0007, #173); it is part of creating the
            // study, not a setup change.
            let unit = super::geometry_import::new_study_unit_system(
                std::path::Path::new(&new.model),
                self.prefs.startup_length_units,
            );
            if let Some((system, _, _)) = &unit {
                self.unit_system = *system;
                // The study's temperature follows the system the file
                // states it in, unless the Startup temperature is chosen
                // (#315).
                self.temperature = self.prefs.startup_temperature(*system);
            }
            let model = new.model.clone();
            let said = match unit {
                // The unit already read: not read again.
                Some((_, said, stated)) => {
                    self.import_step(new.model, Some(stated));
                    Some(said)
                }
                None => {
                    self.finish_geometry_pick(Ok(Some(new.model.into())));
                    None
                }
            };
            if let Some(said) = said {
                self.status = format!("{said} {}", self.status).trim_end().to_owned();
                self.after_preview = Some((model, said));
            }
        }
    }
    pub(super) fn confirm_selection(&mut self, ctx: &egui::Context) {
        // Keep the proposal intact while the document decision owns the modal.
        if self.documents.action_pending() || !self.selection_pending() {
            return;
        }
        // egui derives focus traversal before widgets consume key events. Stop its
        // traversal before creating the controls so the bounded cycle below is
        // the sole owner of Tab (including reverse traversal's deferred focus).
        let reverse = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
        let tab =
            reverse || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
        if tab {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        let first_frame = self.confirmation_focus.is_none();
        if first_frame {
            self.confirmation_focus =
                Some(self.commands_focus.or_else(|| ctx.memory(|m| m.focused())));
            self.documents.selection_prompt_focused = true;
        }
        let template = self
            .pending_template
            .and_then(|t| fluidcraft::template::built_in().get(t));
        let title = if template.is_some() {
            "New case from template"
        } else {
            "New case"
        };
        let ready = self.selection_ready();
        let editable = self.case_editable();
        let mut browse_clicked = false;
        let mut model_clicked = false;
        let mut start_clicked = false;
        let mut cancel_clicked = false;
        let mut cancel_id = egui::Id::NULL;
        let modal = egui::Modal::new(egui::Id::unique("new-case-dialog")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.heading(title);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title);
            });
            let mut controls = Vec::new();
            if let Some(template) = template {
                ui.label(format!("Template: {}. {}", template.title, template.description));
                ui.label(format!(
                    "Flow type: {} (set by the template).",
                    if template.internal() {
                        "Internal flow"
                    } else {
                        "External flow"
                    }
                ));
            } else {
                ui.label("Flow type");
                for (internal, text) in [
                    (true, super::physics::INTERNAL_FLOW),
                    (false, super::physics::EXTERNAL_FLOW),
                ] {
                    let option = ui
                        .add_enabled(
                            editable,
                            egui::RadioButton::new(self.pending_internal == internal, text),
                        );
                    if option.clicked() {
                        self.pending_internal = internal;
                    }
                    controls.push(option);
                }
            }
            ui.label("Fluidcraft creates a Study folder with this name in the location; each Scenario gets its own Case folder inside it. A folder that already has files is never used; the current setup is replaced.");
            let model_label = ui.label("Model (optional, STEP or STL)");
            ui.horizontal(|ui| {
                let field = ui.add_enabled(
                    editable,
                    egui::TextEdit::singleline(&mut self.pending_model).desired_width(300.0),
                );
                let field = field.labelled_by(model_label.id);
                ui.ctx()
                    .accesskit_node_builder(field.id, |node| node.set_label(MODEL_FIELD));
                let choose = ui.add_enabled(editable, egui::Button::new(CHOOSE_MODEL));
                model_clicked = choose.clicked();
                controls.push(field);
                controls.push(choose);
            });
            let name_label = ui.label(NAME_FIELD);
            let field = ui.add_enabled(
                editable,
                egui::TextEdit::singleline(&mut self.pending_name).desired_width(300.0),
            );
            let field = field.labelled_by(name_label.id);
            ui.ctx()
                .accesskit_node_builder(field.id, |node| node.set_label(NAME_FIELD));
            controls.push(field);
            let label = ui.label(LOCATION_FIELD);
            ui.horizontal(|ui| {
                let field = ui.add_enabled(
                    editable,
                    egui::TextEdit::singleline(&mut self.pending_location).desired_width(300.0),
                );
                let field = field.labelled_by(label.id);
                ui.ctx()
                    .accesskit_node_builder(field.id, |node| node.set_label(LOCATION_FIELD));
                let browse = ui.add_enabled(editable, egui::Button::new("Browse…"));
                browse_clicked = browse.clicked();
                controls.push(field);
                controls.push(browse);
            });
            if let Some(problem) = self.pending_study_problem() {
                accessibility::status(ui, problem);
            }
            ui.horizontal(|ui| {
                let cancel = ui.button("Cancel — keep current setup");
                cancel_clicked = cancel.clicked();
                cancel_id = cancel.id;
                let start = ui.add_enabled(ready, egui::Button::new("Start new case"));
                start_clicked = start.clicked();
                if first_frame {
                    cancel.request_focus();
                }
                controls.push(cancel);
                controls.push(start);
            });
            // Explicit cycle in reading order: the dialog owns Tab and focus
            // never lands on the root or behind the modal.
            let order: Vec<_> = controls.iter().filter(|r| r.enabled()).collect();
            let at = order.iter().position(|r| r.has_focus());
            if tab && !order.is_empty() {
                let next = match (at, reverse) {
                    (Some(i), false) => (i + 1) % order.len(),
                    (Some(i), true) => (i + order.len() - 1) % order.len(),
                    // Nothing focused: start again from the safe action.
                    (None, _) => order.iter().position(|r| r.id == cancel_id).unwrap_or(0),
                };
                order[next].request_focus();
            }
            // A worker lock (the folder chooser) disables the focused control;
            // hold focus on it and return there when the lock clears.
            match controls.iter().find(|r| r.has_focus()) {
                Some(focused) => self.selection_focus = Some(focused.id),
                None if !first_frame && !tab => {
                    if let Some(id) = self.selection_focus {
                        ui.memory_mut(|m| m.request_focus(id));
                    }
                }
                None => {}
            }
        });
        if browse_clicked {
            self.browse_case(ctx);
        }
        if model_clicked {
            self.import_geometry(ctx);
        }
        if cancel_clicked {
            self.cancel_selection();
        } else if start_clicked {
            self.request_setup_selection(ctx);
        }
        if modal.should_close() {
            self.cancel_selection();
        }
        if !self.selection_pending() {
            // This frame still owns the modal layer; restore after it is gone.
            self.finish_selection_prompt();
        }
    }
    pub(super) fn start_page(&mut self, ui: &mut egui::Ui) {
        use kit::start_page as h;
        let tile = |id, icon, title, hint, primary, chosen| h::Tile {
            id: h::Label::from(id),
            icon: h::Icon::Kit(icon),
            title: h::Label::from(title),
            hint: h::Label::from(hint),
            primary,
            chosen,
        };
        let new = self.home_section == HomeAction::New;
        let templates = self.home_section == HomeAction::Templates;
        let examples = self.home_section == HomeAction::Examples;
        let example_tiles: Vec<_> = (0..self.examples.catalogue.len())
            .map(|i| h::Tile {
                id: h::Label::from(format!("home:example:{}", self.examples.catalogue[i].id)),
                icon: h::Icon::Kit("open"),
                title: h::Label::from(self.examples.catalogue[i].title.clone()),
                hint: h::Label::from(self.examples.card_hint(i)),
                primary: false,
                chosen: HomeAction::Example(i),
            })
            .collect();
        // A case starts from a template (the primary path) or as a new case.
        let template = tile(
            "home:templates",
            "box",
            "New from template",
            "Start from the Internal flow or External flow setup",
            true,
            HomeAction::Templates,
        );
        let blank = tile(
            "home:blank",
            "new",
            "New case",
            "Start from the default setup",
            false,
            HomeAction::Blank,
        );
        let tiles = if examples {
            example_tiles
        } else if templates {
            (fluidcraft::template::built_in().iter().enumerate())
                .map(|(i, template)| h::Tile {
                    id: h::Label::from(format!("home:template:{}", template.id)),
                    icon: h::Icon::Kit(if template.internal() { "new" } else { "box" }),
                    title: h::Label::from(template.title.clone()),
                    hint: h::Label::from(template.description.clone()),
                    primary: i == 0,
                    chosen: HomeAction::Template(i),
                })
                .collect()
        } else if new {
            vec![
                template,
                blank,
                tile(
                    "home:examples",
                    "help",
                    "Explore examples",
                    "Finished example cases to download and open at Results",
                    false,
                    HomeAction::Examples,
                ),
            ]
        } else {
            vec![
                template,
                blank,
                tile(
                    "home:open",
                    "open",
                    "Open document…",
                    "Restore a saved setup and its retained results",
                    false,
                    HomeAction::Open,
                ),
            ]
        };
        let rail = [
            ("home:start-nav", "Start page", HomeAction::Start),
            ("home:new-nav", "New", HomeAction::New),
            ("home:open-nav", "Open document…", HomeAction::Open),
            ("home:examples-nav", "Examples", HomeAction::Examples),
            (
                "home:templates-nav",
                "New from template",
                HomeAction::Templates,
            ),
        ]
        .into_iter()
        .map(|(id, label, chosen)| {
            h::RailItem::Entry(h::RailEntry {
                id: id.into(),
                label: label.into(),
                shortcut: "".into(),
                selected: chosen == self.home_section,
                enabled: true,
                chosen,
            })
        })
        .collect();
        let samples = Vec::from_iter((0..self.examples.catalogue.len()).map(|i| h::Sample {
            title: self.examples.catalogue[i].title.clone().into(),
            description: self.examples.card_hint(i).into(),
            icon: h::Icon::Kit("open"),
            thumbnail: None,
            chosen: HomeAction::Example(i),
        }));
        let body = if examples {
            h::Body::Tiles(h::Tiles {
                grid: "fluidcraft-home-examples",
                tiles,
            })
        } else {
            h::Body::Start(Box::new(h::Start {
                banner: None,
                actions_title: if templates { "Templates" } else { "Start here" }.into(),
                actions: h::Tiles {
                    grid: "fluidcraft-home-actions",
                    tiles,
                },
                recent_title: "Recent case directories — this session".into(),
                recent_empty: "No recent case directories.".into(),
                recent: self
                    .recent
                    .iter()
                    .enumerate()
                    .map(|(index, path)| h::Recent {
                        title: std::path::Path::new(path)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy(),
                        path: path.as_str().into(),
                        when: "This session".into(),
                        kind: "OpenFOAM directory".into(),
                        security: None,
                        thumbnail: None,
                        thumbnail_failed: true,
                        chosen: HomeAction::Recent(index),
                        menu: vec![],
                    })
                    .collect(),
                samples_title: "Examples — learning, not validation certificates".into(),
                samples,
            }))
        };
        let action = h::show(ui, h::Page {
            id:"fluidcraft-home", name:"Fluidcraft".into(), interactive:self.navigation_enabled(),
            back:Some(h::Back { template:"Resume {name}".into(), document:"current setup".into(), shortcut:"".into(), chosen:HomeAction::Resume, escape:false }),
            rail, title:if examples { "Examples" } else if templates { "Templates" } else if new { "New case" } else { "Welcome to Fluidcraft" }.into(),
            hint:if examples { "Finished example cases, downloaded only when you ask and checked against a pinned SHA-256. Each opens at Results with its base run solved; nothing meshes or solves automatically." } else { "Start from a template or a new case, then set up, mesh, solve and inspect results. Nothing meshes or solves automatically." }.into(),
            error:None, body,
        });
        if let Some(action) = action {
            self.choose_home(action, ui.ctx());
        }
        accessibility::status(ui, &self.status);
        if let Some(job) = &self.job {
            let cancel = ui.button("Cancel operation");
            if cancel.clicked() {
                job.cancel();
                if cancel.has_focus() {
                    self.cancel_return = Some(cancel.id);
                }
            }
        }
        if let Some(recovery) = &self.recovery {
            ui.colored_label(Color32::LIGHT_RED, recovery);
        }
    }
}

#[cfg(all(test, feature = "gui-tests"))]
pub(super) mod tests {
    use super::*;

    /// #41: a file of another size differs without being read; one of
    /// the same size is compared byte for byte.
    #[test]
    fn a_source_of_another_size_differs_at_once() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join("model.stl");
        std::fs::write(&path, b"solid a\nendsolid a\n").unwrap();
        let p = path.to_string_lossy();
        assert!(source_matches(&p, b"solid a\nendsolid a\n"));
        assert!(!source_matches(&p, b"solid a\nendsolid a\n\n"));
        // A shorter source of another size differs too.
        assert!(!source_matches(&p, b"solid a\n"));
        assert!(!source_matches(&p, b"solid b\nendsolid b\n"));
        assert!(!source_matches(
            &dir.path().join("none").to_string_lossy(),
            b""
        ));
    }

    pub(in super::super) fn fixture(name: &str) -> (Workspace, std::path::PathBuf) {
        fixture_with(
            name,
            "solid test
facet normal 0 0 1
outer loop
vertex 0 0 0
vertex 0.04 0 0
vertex 0 0.003 0
endloop
endfacet
endsolid test
",
            1.0,
        )
    }
    /// A STEP import whose converter run is done: `preview` is what the
    /// converter wrote, read at `scale` once the preview finishes.
    pub(in super::super) fn fixture_with(
        name: &str,
        preview: &str,
        scale: f32,
    ) -> (Workspace, std::path::PathBuf) {
        fixture_in(&kept_parent(), name, preview, scale)
    }
    /// One test folder for the whole test run, never removed, for the
    /// fixtures that leave their own folders in it (`fixture_with`,
    /// `step_pipe`); their names hold the process id and the test's name.
    pub(in super::super) fn kept_parent() -> std::path::PathBuf {
        static PARENT: std::sync::LazyLock<std::path::PathBuf> =
            std::sync::LazyLock::new(|| crate::test_dirs::tempdir().unwrap().keep());
        PARENT.clone()
    }
    /// As [`fixture_with`], with the fixture's folder made inside `parent`.
    pub(in super::super) fn fixture_in(
        parent: &std::path::Path,
        name: &str,
        preview: &str,
        scale: f32,
    ) -> (Workspace, std::path::PathBuf) {
        fixture_with_model(parent, name, preview, scale, false)
    }
    /// As [`fixture_in`]; `apart`: the model file is in a folder of its
    /// own beside the snapshot's, so it outlives the snapshot when a new
    /// preview replaces it, as a user's file does.
    pub(in super::super) fn fixture_with_model(
        parent: &std::path::Path,
        name: &str,
        preview: &str,
        scale: f32,
        apart: bool,
    ) -> (Workspace, std::path::PathBuf) {
        let root = parent.join(format!("preview-regression-{}-{name}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let original = if apart {
            let model = parent.join(format!("model-{}-{name}", std::process::id()));
            std::fs::create_dir(&model).unwrap();
            model.join("original.step")
        } else {
            root.join("original.step")
        };
        let staged = root.join("source.step");
        std::fs::write(&original, b"original").unwrap();
        std::fs::write(&staged, b"original").unwrap();
        let path = root.join("preview.stl");
        std::fs::write(&path, preview).unwrap();
        let geometry = original.to_string_lossy().into_owned();
        (
            Workspace {
                geometry: geometry.clone(),
                scale,
                preview_source: Some(PreviewSource {
                    original: geometry,
                    scale: scale.to_bits(),
                    bytes: std::sync::Arc::from(&b"original"[..]),
                    fresh: true,
                    checked: std::time::Instant::now(),
                    check: None,
                    checker: None,
                    staged,
                    successful: false,
                }),
                preview_file: Some(path),
                ..Default::default()
            },
            root,
        )
    }
    /// The New case dialog makes a relative location absolute, from the
    /// current folder it was checked against.
    #[test]
    fn a_relative_location_is_made_absolute() {
        let current = std::env::current_dir().unwrap();
        assert_eq!(
            super::absolute_location("not yet/made"),
            current.join("not yet/made").to_str().unwrap()
        );
        assert_eq!(
            super::absolute_location("/already/absolute"),
            "/already/absolute"
        );
    }
    #[test]
    fn failed_generated_surface_read_replaces_reading_status() {
        let root = crate::test_dirs::tempdir().unwrap();
        let mut app = Workspace {
            case: root.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.load_surface();
        assert_eq!(app.status, "Reading generated surface…");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while app.preview_read.is_some() {
            assert!(std::time::Instant::now() < deadline);
            app.poll_preview();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        // The live status region must announce the failure, not stay "Reading…".
        assert!(
            app.status.starts_with("Generated surface unavailable"),
            "{}",
            app.status
        );
        assert!(app.detail.contains("unavailable"));
        assert!(app.mesh.is_none());
    }
    #[test]
    fn new_case_routes_to_setup_and_home_without_history_or_replayed_picker() {
        for from_new in [false, true] {
            let mut app = Workspace::default();
            if from_new {
                app.choose_home(HomeAction::New, &egui::Context::default());
            }
            app.choose_home(HomeAction::Blank, &egui::Context::default());
            let location = crate::test_dirs::tempdir().unwrap();
            let case = location.path().join("Study 1/Design 1/Scenario 1");
            let case = case.to_string_lossy();
            app.finish_folder_pick(Ok(Some(location.path().into())));
            let before = app.route();
            // A confirmation must be resolved, not navigated behind.
            app.navigate(Route::Home);
            assert_eq!(app.route(), before);
            app.accept_selection();
            assert_eq!(app.route(), Route::Setup(0));
            assert_eq!(app.case, case);
            app.navigate(Route::Home);
            assert_eq!(app.route(), Route::Home);
            assert_eq!(app.case, case);
            assert!(app.folder_pick.is_none() && !app.selection_pending());
        }
    }
    #[test]
    fn routing_has_no_history_each_destination_is_explicit() {
        let mut app = Workspace::default();
        for route in [
            Route::New,
            Route::Templates,
            Route::Setup(0),
            Route::Setup(4),
            Route::Home,
        ] {
            app.navigate(route);
            assert_eq!(app.route(), route);
        }
        // Navigating to the current page is a no-op, and nothing remembers the
        // path taken: Home after a long chain is still just Home.
        app.navigate(Route::Home);
        assert_eq!(app.route(), Route::Home);
        app.navigate(Route::Setup(5));
        app.navigate(Route::New);
        assert_eq!(app.route(), Route::New);
    }
    #[test]
    fn cancelled_pickers_and_confirmations_preserve_route_and_preview() {
        let (mut app, _root) = fixture("navigation");
        app.finish_preview(true);
        drain(&mut app);
        app.case = "destination".into();
        app.zoom = 4.0;
        let staged = app.preview_source.as_ref().unwrap().staged.clone();
        let bounds = app.preview_mesh.as_ref().unwrap().bounding_box();
        app.navigate(Route::New);
        for proposing in [false, true] {
            app.pending_blank = proposing;
            app.finish_folder_pick(Ok(None));
            app.finish_folder_pick(Err("unavailable".into()));
            assert_eq!(app.route(), Route::New);
        }
        app.finish_folder_pick(Ok(Some("replacement-case".into())));
        app.cancel_selection();
        app.choose_home(
            HomeAction::Template(fluidcraft::template::EXTERNAL_FLOW),
            &egui::Context::default(),
        );
        app.cancel_selection();
        assert_eq!(app.route(), Route::New);
        app.navigate(Route::Setup(0));
        for stage in 1..STAGES.len() {
            app.navigate(Route::Setup(stage));
            assert_eq!(app.route(), Route::Setup(stage));
        }
        app.navigate(Route::Home);
        assert_eq!(app.route(), Route::Home);
        assert!(app.preview_ready());
        assert_eq!(app.preview_mesh.as_ref().unwrap().bounding_box(), bounds);
        assert_eq!(app.preview_source.as_ref().unwrap().staged, staged);
        assert_eq!(std::fs::read(staged).unwrap(), b"original");
        assert_eq!(app.case, "destination");
        assert_eq!(app.zoom, 4.0);
    }
    #[test]
    fn the_new_case_check_is_kept_until_an_input_changes_or_start() {
        let location = crate::test_dirs::tempdir().unwrap();
        let mut app = Workspace::default();
        app.choose_home(HomeAction::Blank, &egui::Context::default());
        app.pending_location = location.path().to_string_lossy().into_owned();
        assert_eq!(app.pending_study_problem(), None);
        // The folder fills up behind the dialog: frames keep the answer
        // rather than reading the disk each time...
        let taken = location.path().join(DEFAULT_STUDY_NAME);
        std::fs::create_dir(&taken).unwrap();
        std::fs::write(taken.join("notes.txt"), "keep").unwrap();
        assert_eq!(app.pending_study_problem(), None);
        // ...and Start checks again and refuses.
        app.accept_selection();
        assert!(app.selection_pending());
        assert!(app
            .pending_study_problem()
            .is_some_and(|p| p.contains("already has files")));
        assert!(!taken.join(fluidcraft::study::FIRST_DESIGN).exists());
        // A changed input is checked at once.
        app.pending_name = "Study 2".into();
        assert_eq!(app.pending_study_problem(), None);
        app.pending_name = DEFAULT_STUDY_NAME.into();
        assert!(app.pending_study_problem().is_some());
    }
    #[test]
    fn templates_examples_open_recents_and_resume_record_views_only() {
        let ctx = egui::Context::default();
        let mut app = Workspace::default();
        app.choose_home(HomeAction::New, &ctx);
        app.choose_home(HomeAction::Templates, &ctx);
        assert_eq!(app.route(), Route::Templates);
        app.choose_home(
            HomeAction::Template(fluidcraft::template::EXTERNAL_FLOW),
            &ctx,
        );
        // Start needs the location the dialog asks for.
        app.accept_selection();
        assert_eq!(app.route(), Route::Templates);
        let location = crate::test_dirs::tempdir().unwrap();
        app.pending_location = location
            .path()
            .join("box-case")
            .to_string_lossy()
            .into_owned();
        app.accept_selection();
        assert_eq!(app.route(), Route::Setup(0));
        app.choose_home(HomeAction::Start, &ctx); // Examples link.
        assert_eq!(app.route(), Route::Home);
        app.choose_home(
            HomeAction::Template(fluidcraft::template::EXTERNAL_FLOW),
            &ctx,
        );
        app.pending_location = location
            .path()
            .join("box-case-2")
            .to_string_lossy()
            .into_owned();
        app.accept_selection();
        let second = location
            .path()
            .join("box-case-2/Study 1/Design 1/Scenario 1");
        assert_eq!(app.route(), Route::Setup(0));
        // A chooser result outside the New case dialog changes nothing.
        app.navigate(Route::New);
        app.finish_folder_pick(Ok(Some(location.path().to_path_buf())));
        assert_eq!(app.route(), Route::New);
        assert_eq!(app.case, second.to_string_lossy());
        let (recent, recent_root) =
            fluidcraft::study::Study::create(location.path(), "Recent").unwrap();
        app.remember_case(
            recent
                .case_folder(&recent_root)
                .to_string_lossy()
                .into_owned(),
        );
        app.choose_home(HomeAction::Recent(0), &ctx);
        assert!(matches!(app.route(), Route::Setup(_)));
        app.navigate(Route::New);
        app.choose_home(HomeAction::Resume, &ctx);
        assert!(matches!(app.route(), Route::Setup(_)));
        assert!(app.folder_pick.is_none() && app.pending_template.is_none());
    }
    #[test]
    fn navigation_is_blocked_during_picker_preview_close_and_recovery() {
        for state in 0..4 {
            let mut app = Workspace::default();
            app.navigate(Route::New);
            let (_send, receive) = std::sync::mpsc::channel();
            match state {
                0 => app.folder_pick = Some(receive),
                1 => {
                    let (_send, receive) = std::sync::mpsc::channel();
                    app.preview_read = Some(receive);
                }
                2 => app.closing = true,
                _ => app.recovery = Some("preserve lock".into()),
            }
            app.navigate(Route::Home);
            app.run_menu_command(menu_bar::MenuCommand::Home, &egui::Context::default());
            app.choose_home(
                HomeAction::Template(fluidcraft::template::EXTERNAL_FLOW),
                &egui::Context::default(),
            );
            assert_eq!(app.route(), Route::New);
            assert!(app.pending_template.is_none());
        }
    }
    pub(in super::super) fn drain(app: &mut Workspace) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
        let ctx = egui::Context::default();
        while app.job.is_some() || app.preview_read.is_some() || app.documents.persisting() {
            let outcome = app.job.as_mut().and_then(Job::poll);
            app.lifecycle(&ctx, outcome);
            app.poll_persistence(&ctx);
            app.poll_preview();
            assert!(std::time::Instant::now() < deadline, "worker timeout");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    pub(in super::super) fn wait_for_source_check(app: &mut Workspace) {
        app.preview_source.as_mut().unwrap().checked =
            std::time::Instant::now() - std::time::Duration::from_secs(1);
        app.refresh_preview();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while app.preview_source.as_ref().unwrap().check.is_some() {
            app.refresh_preview();
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    #[test]
    fn readiness_is_cached_but_same_metadata_replacement_invalidates() {
        let (mut app, _root) = fixture("cached-content");
        app.finish_preview(true);
        drain(&mut app);
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&app.geometry)
            .unwrap();
        let times =
            std::fs::FileTimes::new().set_modified(file.metadata().unwrap().modified().unwrap());
        std::fs::write(&app.geometry, b"modified").unwrap();
        file.set_times(times).unwrap();
        // Rendering never reopens the source: cached checks have no filesystem I/O.
        for _ in 0..1000 {
            assert!(app.preview_ready());
        }
        wait_for_source_check(&mut app);
        assert!(!app.preview_ready());
        assert!(app.display_mesh().is_none());
    }
    #[test]
    fn surface_loading_is_owned_bounded_and_blocks_conflicting_actions() {
        let (mut app, root) = fixture("bounded-surface");
        let geometry = root.join("case/constant/geometry");
        std::fs::create_dir_all(&geometry).unwrap();
        std::fs::File::create(geometry.join("large.stl"))
            .unwrap()
            .set_len(32 * 1024 * 1024 + 1)
            .unwrap();
        app.case = root.join("case").to_string_lossy().into_owned();
        app.load_surface();
        assert!(app.preview_read.is_some());
        assert!(!app.case_editable());
        app.preview_geometry();
        assert!(app.job.is_none());
        app.load_surface(); // Must not replace the owned receiver/worker.
        drain(&mut app);
        assert!(app.mesh.is_none());
        assert!(app.detail.contains("32 MiB"));
        assert!(app.preview_reader.is_none());
        app.preview_source.as_mut().unwrap().successful = true;
    }
    #[test]
    fn surface_loading_is_refused_during_picker_and_preview() {
        for preview in [false, true] {
            let mut app = Workspace::default();
            if preview {
                let (_send, receive) = std::sync::mpsc::channel();
                app.preview_read = Some(receive);
            } else {
                let (_send, receive) = std::sync::mpsc::channel();
                app.folder_pick = Some(receive);
            }
            let status = app.status.clone();
            app.load_surface();
            assert_eq!(app.status, status);
            assert!(app.preview_reader.is_none());
        }
    }
    #[test]
    fn same_path_change_invalidates_and_snapshot_stays_exact() {
        let (mut app, root) = fixture("same-path");
        app.finish_preview(true);
        drain(&mut app);
        assert!(app.preview_ready());
        assert_eq!(
            app.display_mesh().unwrap().bounding_box().1,
            [0.04, 0.003, 0.0]
        );
        std::fs::write(&app.geometry, b"replacement").unwrap();
        wait_for_source_check(&mut app);
        assert!(!app.preview_ready());
        app.refresh_preview();
        assert!(app.preview_mesh.is_none());
        assert_eq!(
            std::fs::read(&app.preview_source.as_ref().unwrap().staged).unwrap(),
            b"original"
        );
        drop(app);
        assert!(!root.exists());
    }
    #[test]
    fn change_during_preview_cannot_approve_new_bytes() {
        let (mut app, root) = fixture("during");
        std::fs::write(&app.geometry, b"replacement").unwrap();
        app.finish_preview(true);
        drain(&mut app);
        assert!(!app.preview_ready());
        assert!(app.display_mesh().is_none());
        drop(app);
        assert!(root.exists()); // Failed freshness verification retains staging.
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn case_switch_surface_and_check_keep_dedicated_preview() {
        let (mut app, root) = fixture("case");
        app.finish_preview(true);
        drain(&mut app);
        let bounds = app.display_mesh().unwrap().bounding_box();
        app.set_case(
            root.join("missing-case").to_string_lossy().into_owned(),
            None,
        );
        app.load_surface();
        drain(&mut app);
        assert!(app.mesh.is_none());
        assert!(app.preview_ready());
        assert_eq!(app.display_mesh().unwrap().bounding_box(), bounds);
        app.start(Command::Check);
        drain(&mut app);
        assert!(app.preview_ready());
        assert_eq!(app.display_mesh().unwrap().bounding_box(), bounds);
    }
    #[test]
    fn parse_failure_retains_staging_after_reader_join() {
        let (mut app, root) = fixture("failure");
        std::fs::write(app.preview_file.as_ref().unwrap(), "invalid").unwrap();
        app.finish_preview(true);
        drain(&mut app);
        assert!(app.preview_reader.is_none());
        assert!(app.detail.contains("staging retained"));
        drop(app);
        assert!(root.join("source.step").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_preview_failure_before_the_faces_names_no_faces_file() {
        let (mut app, root) = fixture("no-faces");
        // A failure before the faces are written leaves only the model's
        // copy in the staging folder (#173).
        app.preview_file = Some(root.join("faces.stl"));
        app.finish_preview(false);
        drain(&mut app);
        assert!(!app.detail.contains("faces.stl"), "{}", app.detail);
        assert!(
            app.detail.contains("no faces were written"),
            "{}",
            app.detail
        );
        assert!(
            app.detail.contains(&root.display().to_string()),
            "{}",
            app.detail
        );
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn teardown_joins_reader_before_removing_snapshot() {
        let (mut app, root) = fixture("drop-reader");
        app.preview_source.as_mut().unwrap().successful = true;
        let staged = app.preview_source.as_ref().unwrap().staged.clone();
        let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let signal = finished.clone();
        app.preview_reader = Some(PreviewReader(Some(std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            assert!(staged.exists());
            signal.store(true, std::sync::atomic::Ordering::SeqCst);
        }))));
        drop(app);
        assert!(finished.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!root.exists());
    }
    #[test]
    fn changed_source_blocks_create_without_writing_case() {
        let (mut app, root) = fixture("create-refused");
        app.finish_preview(true);
        drain(&mut app);
        std::fs::write(&app.geometry, b"replacement").unwrap();
        let destination = root.join("must-not-exist");
        app.start(Command::New {
            domain: None,
            internal_flow: None,
            faces: None,
            initial: None,
            solve_settings: None,
            environment_pressure_pa: None,
            path: destination.clone(),
            fluid: Some("water".into()),
            fluid_file: None,
            temperature_k: Some(app.materials.environment.temperature_k),
            fluid_overrides: None,
            material: None,
            overwrite: false,
            geometry: Some(app.geometry.clone().into()),
            scale: app.scale,
            layers: false,
            solidcraft: None,
        });
        assert!(app.job.is_none());
        assert!(!destination.exists());
        assert!(app.status.contains("preview again"));
    }
    #[test]
    fn completion_frame_close_waits_for_reader_join() {
        let (mut app, root) = fixture("close");
        let ctx = crate::text::test_context();
        let commands = super::super::tests::close_frame(&mut app, &ctx, Some(Ok(())), true);
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(!commands.contains(&egui::ViewportCommand::Close));
        drain(&mut app);
        assert!(app.preview_reader.is_none());
        let commands = super::super::tests::close_frame(&mut app, &ctx, None, false);
        assert!(commands.contains(&egui::ViewportCommand::Close));
        drop(app);
        assert!(!root.exists());
    }
    #[test]
    #[ignore = "requires real SolidCraft CLI and FLUIDCRAFT_REAL_STEP"]
    fn real_converter_preview_create_journey() {
        let input = std::env::var("FLUIDCRAFT_REAL_STEP").expect("real supported STEP fixture");
        let root = std::path::PathBuf::from(
            std::env::var("FLUIDCRAFT_REAL_EVIDENCE").expect("evidence directory"),
        );
        let original = root.join("journey.step");
        std::fs::copy(input, &original).unwrap();
        let mut app = Workspace {
            geometry: original.to_string_lossy().into_owned(),
            scale: 0.001,
            case: root.join("created-case").to_string_lossy().into_owned(),
            // The real converter, found as the app finds it.
            converter: None,
            ..Default::default()
        };
        app.preview_geometry();
        drain(&mut app);
        assert!(app.preview_ready(), "{} {}", app.status, app.detail);
        let bounds = app.preview_mesh.as_ref().unwrap().bounding_box();
        println!(
            "REAL_PREVIEW triangles={} bounds={bounds:?}",
            app.preview_mesh.as_ref().unwrap().triangles.len()
        );
        let snapshot = app.preview_source.as_ref().unwrap().staged.clone();
        std::fs::copy(&snapshot, root.join("approved-source.step")).unwrap();
        app.start(Command::New {
            domain: None,
            internal_flow: None,
            faces: None,
            initial: None,
            solve_settings: None,
            environment_pressure_pa: None,
            path: app.case.clone().into(),
            fluid: Some("water".into()),
            fluid_file: None,
            temperature_k: Some(app.materials.environment.temperature_k),
            fluid_overrides: None,
            material: None,
            overwrite: false,
            geometry: Some(app.geometry.clone().into()),
            scale: app.scale,
            layers: false,
            solidcraft: None,
        });
        // Source changes after dispatch must not affect Create's immutable input.
        std::fs::write(&original, b"changed during creation").unwrap();
        drain(&mut app);
        assert!(
            app.status.starts_with("Operation completed"),
            "{} {}",
            app.status,
            app.detail
        );
        assert_eq!(app.recent, vec![app.case.clone()]);
        app.load_surface();
        drain(&mut app);
        assert_eq!(app.mesh.as_ref().unwrap().bounding_box(), bounds);
        wait_for_source_check(&mut app);
        assert!(!app.preview_ready());
        println!("REAL_CREATE bounds match approved preview; original replacement ignored; no mesh/solve or physics claim");
    }
}
