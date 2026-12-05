# Linux installs are a user-level AppImage, and updates are signed with ML-DSA-87

The first release is Linux-only (ADR 0018). The app must install with one command or one click and at most one admin prompt, and that prompt already belongs to the first-run "Set up solver" step. Help → Check for updates… must also be able to prove that a download really comes from this project.

- **Ubuntu (the newest LTS, ADR 0018):** an AppImage, built on the oldest Ubuntu LTS that GitHub's hosted runners still offer, so one download also runs on older releases (a build made on a rolling distribution needs a newer glibc than any LTS has). The build host is a fixed runner label: it is moved by hand, in a release pull request, when GitHub announces that runner's retirement (CONTRIBUTING.md, Releases; amended 2026-12-04). The documented install is one command that runs a user-level script, with no admin rights. The script downloads only with `curl`, which keeps every redirect on https and stops a download past its listed size; GNU Wget can't do either for a single file. Ubuntu's desktop doesn't include curl, so there the script first asks for `sudo apt install curl`, once (amended 2026-12-04). The script:
  - downloads the AppImage into the user's home folder;
  - checks it against the SHA-256 in the release manifest before marking it executable, and also checks the manifest's ML-DSA-87 signature when the system OpenSSL can (version 3.5 or newer);
  - writes a menu entry and icon under `~/.local/share` with an absolute path;
  - checks for a setuid `fusermount`/`fusermount3` and explains the fallback if it is missing.

  A bare AppImage download is not the documented route: the default file manager won't open it until it's marked as executable. Ubuntu has installed FUSE 3 by default since 22.04, and the AppImage runtime has FUSE built in, so `libfuse2` is not needed.
- **Arch:** the AUR `-bin` package from ADR 0018. It repackages the same release binary, and pacman owns the files.
- **No `.deb` and no Flatpak** in the first release. Installing a `.deb` needs an admin prompt every time, and a Flatpak sandbox can't run the solver installed on the machine.
- **Update signatures:** each release publishes a small manifest with the version and the SHA-256 of each download. The manifest is signed with **ML-DSA-87** (FIPS 204) using OpenSSL. The app has the public key built in, checks the signature with `aws-lc-rs`, and accepts an update only when the signed version is the one being offered. The private key stays offline with the maintainer, encrypted with a password and backed up. Releases are signed locally, not in CI.
- **No paid code signing:** the first release needs no Apple or Windows signing accounts. That choice comes back with the macOS and Windows release.
- **Immutable releases** are turned on before the first release, so tags and published files can't be changed afterwards.

## Considered options

- **minisign (Ed25519) for update signatures:** rejected. The NSA advisory of 2026-12-01 ("Immediate Actions to Push Toward Post-Quantum") lists EdDSA among the algorithms to inventory and replace, and points to ML-DSA. minisign only signs with Ed25519, and its maintainer has said it won't add ML-DSA. RSA-3072 is allowed only as a stopgap, so it was skipped too.
- **Checking the ML-DSA-87 signature in the install script on every Ubuntu release:** not possible. ML-DSA arrived in OpenSSL 3.5.0, and Ubuntu 22.04 and 24.04 ship OpenSSL 3.0. A separate verifier program would come over the same HTTPS connection as the script, so it would add no trust. The first install relies on HTTPS from GitHub and immutable releases; every update after that is checked against the signature by the app.
- **SLH-DSA (hash-based signatures):** a conservative alternative. ML-DSA-87 was chosen because the advisory names it, OpenSSL and `aws-lc-rs` both support it in their stable releases, and its signatures are smaller.
- **cargo-packager's updater:** rejected, because it verifies only minisign signatures. cargo-packager still builds the AppImage, and the update button uses a small updater of our own.
- **A `.deb` for Ubuntu:** rejected. Each install and update needs admin rights, and opening a local `.deb` by double-click is unreliable on 22.04.

## Consequences

- The release steps include signing the manifest on the maintainer's machine. Losing the key means installed copies can't verify updates; rotating it means shipping the new public key in a release signed with the old one.
- An AUR install updates through pacman, so the update button can't replace its files and has to point to the package manager instead.
- Release testing installs the AppImage with the install script on the newest Ubuntu LTS, and refuses a tampered download (ADR 0020).
