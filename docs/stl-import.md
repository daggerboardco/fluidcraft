# STL import contract

Import accepts nonempty binary STL with exactly the declared triangle count, or
one ASCII solid with complete three-vertex facets. Binary headers are arbitrary;
exact binary length takes precedence over ASCII-looking header words.

ASCII requires a solid header on its own line, complete facet/normal/outer loop,
three vertices, endloop/endfacet, and endsolid. Whitespace within the facet body
is flexible. Names may contain spaces; an optional closing name must match the
opening name by whitespace-separated tokens. Multiple solids are not flattened.
Empty input, extra vertices, missing terminators and extra binary bytes fail.

All numeric components must be finite, scale must be finite and positive, and
scaled coordinates must remain finite. Parse/validation failure leaves an existing
normalized output unchanged and does not create a new normalized output. Exporter
temporary files may remain for diagnosis; general I/O failure is not an atomic-write
guarantee. These checks do not establish surface closedness, orientation, domain
selection or CFD suitability.

Run the CLI regressions with FLUIDCRAFT_TEST_BINARY set to the built executable:

    python3 -m unittest discover -s scripts -p 'test_*.py'

## Export staging

Each conversion reserves a new private directory beside the normalized output.
Existing files and directories are never reused as exporter output. Successful
conversion removes its known temporary STL and then its empty staging directory.
Failure retains staging for diagnosis; cleanup is best-effort and never recursive.
After inspecting a failed attempt, users may remove its retained staging directory.

This isolates temporary artifacts, including concurrent conversions with matching
output stems. It does not serialize writers to the same final path, make final
writes atomic, or sandbox a malicious exporter/same-user process. A limit of 1,024
occupied candidate names causes an explicit reservation failure rather than reuse.

## Generated-case surface names

Case generation preserves input stems containing an ASCII letter followed only by
ASCII letters, digits or underscores, except the External volume's face patches
xMin, xMax, yMin, yMax, zMin and zMax and the box's patch names before #182 (inlet,
outlet, lowerWall, upperWall and sideWalls). All other stems map to importedSurface.
This includes spaces, punctuation, non-ASCII names and names beginning with digits.
The source path itself is unchanged and passed directly to the exporter.

The same name controls the normalized STL filename, meshing/refinement/layer
entries and all generated field boundary entries. This prevents invalid dictionary
syntax and collisions with background boundaries. Only one imported surface is
supported; this is not persistent multi-part identity or fluid-region validation.
Standalone geometry conversion retains the explicitly requested output filename.

## Facet degeneracy

Normalized output rejects facets whose scaled vertices have a zero cross product
computed in double precision from all three vertex origins. Trying each origin avoids losing a short edge through subtraction at a distant vertex. Checks use the single-precision coordinates actually
written, so duplicate/collinear vertices and collapse during unit conversion fail
before an existing output is touched. No minimum-area or aspect-ratio tolerance is
imposed. No universal floating-point classification guarantee is made. This floating-point preflight
is not an exact geometric predicate or a guarantee of closedness, consistent
orientation, intersection-free surfaces, mesh suitability or CFD accuracy.
