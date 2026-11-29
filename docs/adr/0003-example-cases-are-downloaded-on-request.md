# Example cases are downloaded on request, not stored in the repository

An **Example case** ships its geometry (STEP, and the fluid region as STL) and the base run's mesh and solved results. That is tens of MB per example, and the solved results change whenever the generated case changes. Storing them in git would grow the repository permanently, and every user would download them whether they want examples or not.

Example cases are therefore published as versioned archives attached to GitHub Releases. Each archive is a **Share file** of the example's design study (see CONTEXT.md). The app lists the available examples and downloads one only when the user asks for it. Each download is verified against a SHA-256 checksum pinned in the app before it is unpacked. The repository keeps only the small inputs that the release build needs to regenerate an archive.

While the repository is private, release downloads need repository access, so example downloads work only for collaborators. They become public when the repository is made public at release time. We chose this over a separate public examples repository.

The pipe model is the owner's own work, released under Apache-2.0 with the rest of Fluidcraft.

## Considered options

- Commit the solved results to git: rejected, because history grows with every regeneration.
- Bundle the results in the installer: rejected, because everyone downloads them whether they want examples or not.
