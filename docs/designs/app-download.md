# Cyber.app as a download

Status: replaced by [Installing and updating Cyber.app](app-install.md), which keeps this document's signing order. Notarising is done with `app/scripts/notarise.sh`, as that design describes.

## The problem

Cyber.app is built from source today (`app/scripts/bundle.sh`), which needs Rust, the pinned toolchain and a GPUI build of several minutes. Most people who would use the app will not do that. The maintainer has no Apple Developer ID, so the app cannot be signed with one or notarised, and a downloaded app that is neither is stopped by Gatekeeper when the browser marked it as downloaded.

## What changes for a user

```sh
cyber app install          # or: curl -fsSL …/install.sh | sh -s -- --app
```

downloads `Cyber-<version>-macos.tar.gz` and its `.sha256` from the GitHub release of the same version as the CLI, checks the checksum, unpacks `Cyber.app` into `~/Applications` (no `sudo`), and records it in `~/.cyber/install.json`. It opens from Spotlight, Launchpad or `open ~/Applications/Cyber.app` like any app. `cyber app status` prints the installed version and whether the bundle still has the recorded checksum; `cyber app uninstall` removes the bundle it installed and its record. `cyber doctor` gains an `app` row when an app is recorded. The Claude Code plugin's `/cyber:setup` and the Codex plugin's `$cyber` offer `cyber app install` after the CLI, on macOS, only on a yes.

For a browser download from the releases page, the docs say plainly that the app is not notarised, and how to open it the first time: try to open it once, then System Settings › Privacy & Security › **Open Anyway** next to "Cyber was blocked", and confirm.

## Why this works without a Developer ID

- **Ad-hoc signed.** The release bundle is signed with `codesign --sign -` (an ad-hoc signature: no identity, no certificate). Apple silicon runs only signed code, and an ad-hoc signature is enough for code the system has not been told came from the internet. No other account's certificate is ever used.
- **No quarantine from curl.** Gatekeeper's check runs on files with the `com.apple.quarantine` extended attribute, which browsers and other apps that adopt the attribute set on what they download. `curl` and `tar` do not set it, so a bundle that `cyber app install` fetched with `curl` and unpacked with `tar` opens without the "unidentified developer" stop.
- **The checksum is the trust.** The bundle is the release's: `cyber app install` refuses it unless its SHA-256 matches the `.sha256` published beside it, as `install.sh` does for the CLI. The record in `install.json` lets `doctor` notice a bundle changed after install.
- **cyber never strips quarantine.** It never runs `xattr` on anything, and the docs never suggest `xattr -d`. A bundle the person downloaded in a browser keeps its quarantine, and Gatekeeper's prompt stays the person's decision.

## The release asset

The release workflow gains a macOS job: Cyber.app built for `aarch64-apple-darwin` and `x86_64-apple-darwin`, the two binaries joined with `lipo` into one universal binary, bundled by `app/scripts/bundle.sh` (Info.plist with the version, the icon), signed ad hoc, then `Cyber-<version>-macos.tar.gz` (one top-level `Cyber.app/`) and `Cyber-<version>-macos.tar.gz.sha256` (`<hex>  <name>`, as the CLI's), attached to the release beside the CLI's assets. `app/scripts/release-app.sh <version>` does the same locally.

## Signing order

The bundle holds two programs: the app, `Contents/MacOS/cyber-app`, and the engine, `Contents/Helpers/cyber` ([the engine in the app](welcome-rebuild.md#the-engine-in-the-app-d2-a)).

- **Helper first, then the app.** `app/scripts/bundle.sh` signs `Contents/Helpers/cyber`, then the bundle, in the same mode for both: ad hoc (`codesign --sign -`), or with `CYBER_SIGN_IDENTITY` set, the hardened runtime and a secure timestamp. The app's seal is made last so that it covers the signed helper. Signing the app alone does not sign the helper, and a helper left ad hoc under a Developer ID app fails notarisation.
- **Verified.** `bundle.sh` ends with `codesign --verify --strict --deep` on the bundle. `app/scripts/check-bundle.sh <zip or Cyber.app>` repeats it on the unpacked zip, and also checks that the helper is executable and that its `onboard status` prints an `engine.contract` at or above the app's `ONBOARD_CONTRACT`: an engine pull request raises the contract before the app pull request that needs it. `app.yml` runs both on every pull request that touches the app or the engine, and the release job runs the check on the zip it will attach.
- **Notarising is `app/scripts/notarise.sh`.** The release job and the maintainer run the same script. It signs the helper and then the app with the Developer ID, in that order, with `codesign --force --options runtime --timestamp --sign "$IDENTITY"`, runs the same verify, submits the zip with `xcrun notarytool submit … --wait`, stops with Apple's log when the result is not Accepted, staples the ticket with `xcrun stapler staple`, checks `stapler validate` and `spctl`, and writes the zip under its plain name. The identity, the API key's path and id and its issuer come from the environment, and the script refuses to start without them. CI holds the key only as repository secrets, writes it to a temporary file for the step and deletes it; without it the release ships the zip signed and named `-not-notarised`, or `-unsigned` without a certificate.

## install.json

`install.sh` writes the CLI's record (`version`, `target`, `binary`, `sha256`, `asset`, `asset_sha256`). `cyber app install` adds one key and keeps the rest:

```json
"app": {
  "version": "0.7.1",
  "path": "/Users/you/Applications/Cyber.app",
  "asset": "Cyber-0.7.1-macos.tar.gz",
  "asset_sha256": "…",
  "binary_sha256": "…"
}
```

`binary_sha256` is the checksum of `Contents/MacOS/cyber-app`, which `doctor` and `cyber app status` compare. When there is no `install.json` (cyber built with Cargo), the file is created with the `app` key only. The file stays `0600`.

## The command

`cyber app install [--version <v>] [--dir <folder>]`, `cyber app uninstall`, `cyber app status`. macOS only; elsewhere they say so and exit 1.

- The version is the CLI's own unless `--version` names one. The source is `https://github.com/VanitasCaesar1/cyber/releases/download/v<version>/`, or `CYBER_BASE_URL` (as for `install.sh`: a folder of release files, `file://` or `http://127.0.0.1:…` for tests).
- Download: `curl -fL` into a new temporary folder, with a progress bar on a terminal (a line with the size and time otherwise), a 15-second connect timeout and a 30-second stall limit (under 1 byte a second). A failed download says why (timed out, refused, no such release) and that running `cyber app install` again retries; nothing is installed. Unpack: `tar -xzf` there; the archive must hold exactly `Cyber.app/` with `Contents/MacOS/cyber-app` and an `Info.plist` whose `CFBundleShortVersionString` is the version asked for.
- Install: the old bundle, if any, is moved aside, the new one moved into `--dir` (default `~/Applications`, created if missing), the old one deleted. Then the record. If Cyber is running, it says to quit and reopen it.
- Uninstall removes only the path recorded, and only if its name is `Cyber.app`.

## Tests

- `crates/cyber/tests/app.rs` (macOS): a synthetic bundle packed as a release in a temporary folder and served as `file://`; install into a scratch `--dir` with a scratch `HOME`; the record, the checksum, a refused tampered archive, a refused wrong version, `status`, `doctor`'s row before and after the binary is changed, and `uninstall`. No real `~/Applications` is touched.
- `scripts/setup-e2e/run.sh … app`, by hand before a release: the real release-built bundle served on 127.0.0.1, `install.sh --app` in a scratch `HOME`, the bundle checked to carry no quarantine attribute, and launched in the background from the scratch folder (`open -g -n`), captured by window id and closed.

## Alternatives

- **A `.dmg` or `.zip` for the browser.** Same Gatekeeper prompt, more packaging; the tarball serves both paths.
- **Homebrew cask.** Casks are expected to be signed and notarised; without a Developer ID the cask would need `--no-quarantine`, which strips the check this design keeps. Not for an unsigned or un-notarised zip: `scripts/release.sh` writes `cyber.cask.rb` only for the notarised zip, under its plain name.
- **Removing quarantine in the installer.** Rejected: it would teach people to turn off a check for software they did not verify.
