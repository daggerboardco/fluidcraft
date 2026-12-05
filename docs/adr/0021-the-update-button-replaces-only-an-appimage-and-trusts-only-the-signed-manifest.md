# The update button replaces only an AppImage, and trusts only the signed manifest

Help → Check for updates… is the release's manual update path (#82). It updates the app only, never the solver (ADR 0018). Each release publishes a manifest signed with ML-DSA-87 (ADR 0019). The background **Update check** from #53 stays off by default and only notifies. This records how the button behaves on Linux, the only platform in the first release.

- **Where it checks:** one plain download, `https://github.com/daggerboardco/fluidcraft/releases/latest/download/latest.json`, and its detached signature `latest.json.sig`. No GitHub API calls, so no rate limit. The manifest holds the format number, the version, the release date, the release notes and, for each download, its file name, URL and SHA-256.
- **What it trusts:** nothing in the manifest is shown or used until its signature checks out against the public key built into the app. A version is offered only when the signed version is newer than the running one. Pre-releases are never offered, and an older signed manifest offers nothing, so a replayed one can't downgrade the app.
- **The dialog:** one dialog, **Check for updates**, that moves through these states:
  - *Checking…*, with Cancel.
  - *Up to date:* "Fluidcraft 0.2.0 is the newest version."
  - *Update available:* "Fluidcraft 0.3.0 is available. You have 0.2.0." Below that is **What's new in 0.3.0**: the notes from the signed manifest, which are that version's CHANGELOG section, shown as plain text, with a link to all release notes on GitHub. The download size is shown. Buttons: **Download and install** (default) and **Later**. If the new version pins a newer solver pack, the notes say so; the solver isn't touched here, and the app asks before upgrading it on the next start (ADR 0018).
  - *Can't check:* "Couldn't reach the release server to check for updates." The reason (offline, timeout, HTTP status) is shown, with **Try again** and **Close**. A missing release (404) reads "No release has been published yet."
  - *Signature check failed:* "The update information didn't pass its signature check, so nothing was downloaded and nothing changed." This has **Report an issue** (the #53 dialog, with the failure in the report) and **Close**, but no Try again. It's the one state that points to tampering, so it never reads like a network hiccup.
- **Download progress:** the same dialog shows a progress bar with megabytes done and the total, and **Cancel**. The file downloads to a new hidden partial file in the AppImage's folder with a name no other file has (`.Fluidcraft.AppImage.<process>-<n>.part`, created only if that name is free), so the final rename stays on one file system and a file already there is never touched. The app keeps working behind the dialog, and a running mesh or solve isn't touched. When the download finishes, its SHA-256 is checked against the signed manifest. On a mismatch, the partial file is deleted and the dialog says "The download didn't match the signed checksum, so it was deleted. Nothing changed." Cancel and every failure delete the partial file this download made, and nothing else.
- **Installing:** the verified file is marked executable and renamed over the running AppImage, keeping its path and name, so the menu entry from the install script still works. The running copy keeps its mounted image until it exits. There's no rollback copy: running the install script again installs any published version, and releases can't be changed afterwards (ADR 0019).
- **The restart offer:** "Fluidcraft 0.3.0 is installed. It starts the next time you open Fluidcraft." Buttons: **Restart now** (default) and **Later**. Restart now goes through the normal close path, so unsaved documents get the usual prompt and cancelling it cancels the restart. It then starts the new AppImage. While a mesh or solve is running, Restart now is disabled with "Wait for the run to finish or stop it first." Later leaves the old version running until the user quits.
- **On an AUR install:** pacman owns the files, so the button never replaces them. The check, the signature and the notes work the same, but the update state ends with "Fluidcraft was installed with pacman. Update the `fluidcraft-bin` package with your AUR helper, then restart Fluidcraft." with **Copy package name** and **Close**. The same applies to any install the app can't replace: it isn't an AppImage, or the AppImage's folder isn't writable. Those installs say "This copy of Fluidcraft can't update itself", with a link to the release page.
- **How the app tells:** an AppImage is recognised by the `APPIMAGE` path that its runtime sets, and replacing it needs a writable folder. An executable under `/usr` counts as package-manager owned. The app never runs pacman to find out.
- **The background check (#53):** when it is on and finds a newer signed version, it shows a one-line notice in the Output bar's Messages: "Fluidcraft 0.3.0 is available: Help → Check for updates…". It never downloads, and an unsigned or forged manifest shows nothing. The notice repeats at most once a day, and Preferences → Security turns the check off.

## Considered options

- **Release notes from the GitHub release page or the API:** rejected. They aren't covered by the signature, and the API is rate-limited. The signed manifest carries the notes.
- **Showing the notes of every skipped version:** rejected for now. The manifest carries the newest version's notes, plus a link to the full list. Carrying a growing history in every manifest isn't worth it yet.
- **Opening the release page in the browser instead of installing (Download now):** kept only for installs the app can't replace. For an AppImage, the app can verify and install by itself with no admin rights, which is the point of the button.
- **Self-updating a pacman-owned install:** rejected. It would fight the package manager and leave its database wrong.
- **A rollback copy of the previous AppImage:** rejected. It doubles disk use, and the install script can already put back any published version.
- **"Check again in N days" and "never check" buttons in the dialog:** rejected. The manual button checks only when asked, and the background check is turned off in Preferences, in one place.
- **Updating the solver from the same dialog:** rejected by ADR 0018. Solver upgrades are asked for separately on start.

## Consequences

- The release steps add the CHANGELOG section of the version to the manifest before it's signed.
- The install script saves the AppImage as `Fluidcraft.AppImage`, whatever the release's download is called, so updates keep one path. The version lives in the manifest.
- Release testing (ADR 0020) covers a refused manifest signature and a refused download checksum through the button as well as through the install script.
- `problem_report::RELEASE_CHANNEL` from #53 becomes the `latest.json` URL above.
