# Installing and updating Cyber.app

*   **Author:** Chakravarthi Chintapatla
*   **Status:** In review
*   **Date:** 2026-12-14
*   **Written against:** `main` at b2ff15bb, after [#419](https://github.com/VanitasCaesar1/cyber/pull/419) (notarising in the release, and the cask template)
*   **Revises:** [app-download.md](app-download.md) (accepted for 0.7.1, never built) and the Updates section of [desktop.md](desktop.md#updates)

--------------------------------------------------------------------------------

## Overview

Cyber.app is the desktop app. It carries the `cyber` engine inside it, at `Contents/Helpers/cyber`, and its Welcome puts that engine on the person's `PATH`. Today the only way to get the app is to download a zip from the GitHub release page. [#419](https://github.com/VanitasCaesar1/cyber/pull/419) taught the release to sign, notarise and staple that zip, and to write a Homebrew cask for it, but only when the signing secrets are in the repository. They are not yet, so every release so far ships `-unsigned`, and Gatekeeper stops it.

This design gives the app two ways in and two ways to update, both ending in a bundle signed with the project's Developer ID and notarised by Apple:

*   **Homebrew:** `brew install --cask vanitascaesar1/tap/cyber` and `brew upgrade --cask cyber`.
*   **The CLI:** `cyber app install` and `cyber app update`, plus `cyber app status` and `cyber app uninstall`.

It builds on #419 rather than beside it: the same `notarise.sh`, the same zip names, the same cask template. What it adds to the release is the Intel build and the app's self-check.

The app itself still opens no network connection and has no update check. Updates are something the person runs.

## The Problem

*   **Nobody can install the app without friction.** A browser download of an unsigned app is quarantined. Gatekeeper blocks it, and the person has to find **Open Anyway** in System Settings. Most people stop there.
*   **There is no update path.** A person on 1.0.0 who wants 1.0.1 has to notice the release, download the zip again, and replace the app by hand. Nothing tells them the engine they put on `PATH` is now older than the app's.
*   **The accepted design no longer matches the project.**
    *   app-download.md was written when there was no Developer ID. Its whole trust model is "the sha256 published beside the archive", and that checksum comes from the same release page as the archive. Anyone who can replace one can replace the other, so it guards against a broken download, not against a swapped one.
    *   It turned down the Homebrew cask only because there was no Developer ID. There is one now (Treato Private Limited, team `CAW7D69X8Q`), and a build has been notarised by hand.
    *   It expects a universal `Cyber-<v>-macos.tar.gz`. The release builds `Cyber-<v>-aarch64-apple-darwin-unsigned.zip`, Apple silicon only.
    *   desktop.md promises more than app-download.md: a signature check, a swap that cannot leave half an app, and keeping the old app when the new one fails to start. app-download.md does none of the last two.
*   **#419 covers half of the release side.** `app/scripts/notarise.sh` signs, notarises and staples, and the release job runs it when the `MACOS_DEVELOPER_ID_*` and `MACOS_NOTARY_*` secrets are set; the maintainer can run the same script by hand. The zip's name says what shipped (`-unsigned`, `-not-notarised`, or the plain name for a notarised app), and `release.sh` fills `packaging/homebrew/cyber.cask.rb.in` only for the plain name. What it leaves open: the build is Apple silicon only, nothing checks that the app starts before it ships, and nothing on the person's side installs or updates it.

## Goals

1.  **One command installs a notarised app that opens without a Gatekeeper prompt**, from Homebrew or from the CLI, on a Mac that has never run Cyber.
2.  **One command updates it**, and the update leaves either the new app or the old one in place, never neither. If the new bundle fails its checks or fails to start, the old one stays.
3.  **The installer trusts the signature, not the page.** `cyber app install` and `cyber app update` refuse any bundle that is not signed by team `CAW7D69X8Q` and accepted by Gatekeeper as notarised, whatever checksum sits beside it. The checksum still catches a broken download.
4.  **`cyber app` never overwrites Homebrew's app.** When the cask installed the app, every `cyber app` command that would change it stops and names the `brew` command instead. Homebrew does not read Cyber's record; when it takes over an app `cyber app install` put there, `cyber app uninstall --forget` clears the stale record.
5.  **The engine follows the app.** After an update, `cyber app status`, `cyber doctor` (a new row) and the app's Needs you name an engine on `PATH` that is older than the app's bundled one, and say how to bring it up to date. "Older" means a lower contract number, as the app already decides ([welcome-rebuild.md](welcome-rebuild.md)); a version gap is shown for information only. Nothing runs on the person's behalf without them.
6.  **The release publishes what the installers need**, in one documented sequence the maintainer can follow: the notarised zip and its `.sha256` on the GitHub release, and a cask file for the tap.

## Non-Goals

*   **An in-app updater or update check.** The app stays offline ([desktop.md](desktop.md), "Not online"). An opt-in check is a separate design.
*   **Where the signing key lives.** #419 lets the release job notarise when the secrets are set, and the maintainer run the same script by hand when they are not. Whether to add the secrets is the owner's decision; this design works either way.
*   **Automatic or background updates.** No launchd job, no update on start.
*   **Delta or partial updates.** Each update downloads the whole zip.
*   **Linux and Windows.** The `cyber app` commands are macOS only and say so elsewhere.
*   **Publishing.** Tags, releases and pushes to the tap stay the owner's. This design says what they publish, not who presses the button.
*   **Changing the CLI's own install** (`install.sh`, the `cyber` formula). They are untouched, except that `install.sh --app` may start to mean something.

## Open Questions

None. A fresh-context review on 2026-12-15 (design, codebase accuracy, implementation readiness) raised the gaps this revision closes.

## Decisions taken while drafting

*   **Intel Macs are supported** with a second zip. The release builds the app and its engine once per chip, `aarch64-apple-darwin` and `x86_64-apple-darwin`; the cask and the CLI pick the zip for the Mac's chip. Nobody has run the app on Intel yet, so the Intel build gets its own checks (see Risks).
*   **The CLI installs to `/Applications`**, where the cask also puts the app, so a Mac has one Cyber.app. A standard (non-admin) account cannot write there; the install stops and says so.
*   **An update is checked three ways and can be undone.** Before the swap: the signature, the bundled engine, and a headless self-check of the app. After the swap: the old app is kept, and `cyber app rollback` puts it back.
*   **An app nobody recorded is replaced only after a yes.** `cyber app install` shows the version it found and asks; without a terminal it needs `--replace`. The replaced app becomes the copy rollback restores. Because such an app (a hand-installed 1.0.0, a developer's build) cannot pass the team checks, rollback restores it after its own yes rather than checking it.
*   **Install fetches the latest release,** like update, not the CLI's own version. An older CLI on `PATH` then shows as an older engine in the app, which offers to update it.
*   **An open app is quit only after a yes.** The CLI asks, sends the standard quit request and waits up to 10 seconds; it never kills the app.

## Technical Plan

### What the release publishes

#419 already decides the names, and this design keeps them. For each version `v` and each chip `t` (`aarch64-apple-darwin`, and from this design on `x86_64-apple-darwin`), the release carries one of:

*   `Cyber-<v>-<t>.zip`: signed with the Developer ID (helper first, then the app), notarised, stapled. Only this name is installed by the cask or by `cyber app`.
*   `Cyber-<v>-<t>-not-notarised.zip`: signed, not notarised.
*   `Cyber-<v>-<t>-unsigned.zip`: signed ad hoc.

each with its `.sha256` (`<hex>  <name>`). The release also attaches `cyber.cask.rb`, written by `release.sh` only when the plain-named zips are there. The tap (`VanitasCaesar1/homebrew-tap`) gets it as `Casks/cyber.rb` when the owner copies it there.

`cyber app install` and `update` look only for the plain name. A release that has only `-unsigned` or `-not-notarised` zips is reported as "not notarised yet", and nothing is installed.

### The release sequence

```text
 tag v<v>  ──►  release.yml (CI)
                 ├─ CLI tarballs + cyber.rb (as today)
                 └─ app job, once per chip (new: the Intel row),
                    fail-fast off
                     bundle.sh ─► check-bundle.sh (which now runs the
                                  app's --self-check)
                     certificate and key ─► notarise.sh ─► Cyber-<v>-<t>.zip
                     certificate only    ─► Cyber-<v>-<t>-not-notarised.zip
                     neither             ─► Cyber-<v>-<t>-unsigned.zip
                 └─ publish: the CLI always; each app row that succeeded;
                    cyber.cask.rb only when both plain-named zips are there
                          │ (no secrets)
 maintainer's Mac         ▼
   from a checkout at the tag:
   gh run download the app artifacts; for each zip, once per zip:
     app/scripts/notarise.sh <zip> <dist>        (the same script)
   scripts/release.sh <v> --no-build             (writes cyber.cask.rb)
   owner: gh release upload v<v> …; copy cyber.cask.rb to the tap's Casks/cyber.rb
```

`notarise.sh` already reads its inputs from the environment (`CYBER_SIGN_IDENTITY`, `CYBER_NOTARY_KEY`, `CYBER_NOTARY_KEY_ID`, `CYBER_NOTARY_ISSUER`), checks `stapler validate` and `spctl` on the stapled folder, and `stapler validate` and `codesign` on the zip unpacked again. In CI, `release.yml` already runs `check-bundle.sh` on the notarised zip. This design adds the same `check-bundle.sh` run to `notarise.sh` itself, so a maintainer's manual run checks the self-check and the contract too. A failed Intel row no longer holds back the CLI: the matrix runs with `fail-fast: false`, and `publish` attaches the CLI and whichever app zips succeeded. Publishing stays the owner's: nothing pushes to the tap.

### The cask

#419's `packaging/homebrew/cyber.cask.rb.in` installs `Cyber.app` into `/Applications`, asks Cyber to quit before Homebrew removes it (`uninstall quit: "dev.cyber.app"`), and says in its caveats to run `cyber hooks uninstall --all` before removing the app. This design changes it in three places:

*   Both chips, in the template's own style: `arch arm: "aarch64-apple-darwin", intel: "x86_64-apple-darwin"` and `sha256 arm: "@SHA_ARM@", intel: "@SHA_INTEL@"`, with the URL's `#{arch}` unchanged and `depends_on arch: :arm64` removed.
*   `depends_on macos:` stays at #419's `>= :big_sur`. Rust's default minimum for `x86_64-apple-darwin` is lower, so `bundle.sh` sets `MACOSX_DEPLOYMENT_TARGET=11.0` for both builds, writes `LSMinimumSystemVersion` `11.0`, and `check-bundle.sh` checks that both binaries' `minos` is `11.0`.
*   `release.sh` writes the cask only when both plain-named zips are there, so a cask never points at one chip only.

It does not link the bundled engine onto `PATH`: the `cyber` formula owns that name in the same tap, and Welcome's Install step already puts the engine in `~/.local/bin`. Homebrew checks the sha256; Gatekeeper checks the notarised signature when the app first opens. The token stays `cyber`, so `brew install cyber` keeps meaning the CLI and the app needs `--cask`.

### The `cyber app` commands

The commands are compiled on every platform. Off macOS each one prints `cyber app is for macOS: Cyber.app runs only there.` and exits 1.

*   **`cyber app install [--version <v>] [--replace]`**: installs the latest release, or `<v>`, when `/Applications/Cyber.app` is missing, or replaces an app this home did not install, after a yes. It takes the latest release, not the CLI's own version. When the CLI on `PATH` is older, the app's Install step shows the engine as older and offers to update it.
*   **`cyber app update [--version <v>]`**: replaces the app with the latest release, or with `<v>`. When the installed version is already that one, it prints `Cyber <v> is already installed.` and changes nothing.
*   **`cyber app rollback`**: puts the previous app back, once.
*   **`cyber app status`**: prints the installed version, who owns the app, the result of `codesign --verify --strict --deep` against the requirement (not `spctl`, which can contact Apple), whether a previous copy is kept, any unfinished journal, and the engine on `PATH` against the app's bundled engine. It reads and repairs nothing, so it is allowed under an agent marker.
*   **`cyber app uninstall [--forget]`**: removes the app it recorded, the previous copy and the record. It leaves the engine on `PATH`, because Welcome or `install.sh` put it there, and says so. With `--forget` it removes only the record and the previous copy. That is for a home whose app Homebrew has since taken over.

**Who may run them.** `install`, `update`, `rollback` and `uninstall` refuse under an agent marker, using `accept::agent_marker` alone, as `cyber onboard install` does (`crates/cyber/src/cmd/onboard/face.rs`). They do not use `accept::person_refusal`, which also demands a terminal. A command asks a question only when it needs a yes: to replace an app, to quit an open app, or to go to an older version. Without a terminal on stdin and stdout it does not ask. It stops with the line for that case and names the flag that answers the question, where there is one (`--replace`). There is no flag for quitting the app or for a downgrade.

**Who owns the app.** These are checked in order, reading only the disk. `brew` is not run.

| Owner | When | `install`, `update`, `rollback`, `uninstall` |
|---|---|---|
| Homebrew | `Caskroom/cyber` exists under `$HOMEBREW_PREFIX` (when set), `/opt/homebrew` or `/usr/local` | change nothing, print `Homebrew installed Cyber.app. Use brew upgrade --cask cyber (or brew uninstall --cask cyber).` and exit 1; `uninstall --forget` still works |
| This home | `<home>/app/record.json` names `/Applications/Cyber.app` and its `binary_sha256` matches the app's `Contents/MacOS/cyber-app` | run as described |
| Another home or account | no matching record, and the app passes the team requirement | treated as this home's after a yes: `Cyber <v> in /Applications was installed from another account or home. Replace it with <new>? The old one is kept for cyber app rollback. [y/N]` |
| Nobody | the app is there and fails the team requirement (an ad-hoc 1.0.0, a developer's build) | `install` replaces it after the replace question; `update` and `rollback` print `Cyber.app in /Applications wasn't installed by cyber app install. Run cyber app install to replace it.` and exit 1 |
| Missing | no `/Applications/Cyber.app` | `install` runs; `update` and `rollback` print `Cyber.app is not installed. Run cyber app install.` and exit 1; `uninstall` prints `Cyber.app is not installed.` and exits 0 |

Three more cases. `install` when this home already owns the app behaves as `update` (the same version rules, the downgrade rule included). `uninstall` when another home or nobody owns the app prints `cyber app uninstall removes only an app this home installed. Cyber.app in /Applications was not; move it to the Trash yourself.` and exits 1. `rollback` when another home owns the app prints `There is no previous Cyber to go back to.` and exits 1, because this home keeps no copy.

The replace question for an app nobody owns is `Cyber <found> is in /Applications, and cyber app install didn't put it there. Replace it with <v>? The old one is kept for cyber app rollback. [y/N]`. `<found>` is its `CFBundleShortVersionString`, or `of unknown version`.

**Which version is latest.** Without `--version`, `install` and `update` find the latest release the way `install.sh` does: `curl -fsLI -o /dev/null -w '%{url_effective}' https://github.com/VanitasCaesar1/cyber/releases/latest`, with no token, reading the version from the `/tag/v<v>` at the end. A version, from there or from `--version`, must be digits in the form `N.N.N` before it is put into a URL or a path. Otherwise the command stops with `<v> is not a version.`.

**No silent downgrade.** `update` without `--version` refuses a latest release older than the installed app, with `The latest release (<latest>) is older than the installed Cyber (<installed>). Nothing changed.` A move to an older version needs `--version <v>` and a yes to `Install the older Cyber <v> over <installed>? [y/N]`. Someone who controls the release page could otherwise point "latest" at an old, genuinely notarised release.

**Tests and other sources.** `CYBER_BASE_URL` names a flat folder of release files, as it does for `install.sh`. It may be `file://…` or `http://127.0.0.1:<port>/…`. With it set, `--version` is required, and there is no latest lookup. `curl` runs with `--proto =https` by default, and `--proto =https,file,http` only when `CYBER_BASE_URL` is a `file://` or `http://127.0.0.1` address.

**Which chip.** `sysctl -n hw.optional.arm64` (as `install.sh` does) decides between `aarch64-apple-darwin` and `x86_64-apple-darwin`, so an Intel CLI running under Rosetta still fetches the Apple-silicon app.

**Which releases can be installed.** Only a release whose app carries both new `Info.plist` keys from pull request 2, `CyberOnboardContract` and `CyberSelfCheck`, and whose plain-named zip is on the release. An older release is refused with `Cyber <v> is older than cyber app supports (it has no self-check). Download it from the release page.` A release with no plain-named zip is refused with `Cyber <v> is not notarised yet. Nothing was installed.`

**The other lines.** Every stop leaves the installed app as it was, prints one line on stderr, and exits 1:

| Case | Line |
|---|---|
| download failed | `Couldn't download <asset> (<curl's reason>). Nothing was installed; run the command again to retry.` |
| checksum | `<asset> doesn't match its .sha256. Nothing was installed.` |
| zip shape | `<asset> doesn't hold exactly one Cyber.app. Nothing was installed.` |
| requirement | `Cyber <v> isn't signed by the Cyber project's Developer ID. Nothing was installed.` |
| `spctl` | `macOS doesn't accept Cyber <v> as notarised (<spctl's line>). Nothing was installed.` |
| engine version | `The engine inside Cyber <v> reports <found>. Nothing was installed.` |
| engine contract | `The engine inside Cyber <v> is older than its app (contract <a>, needs <b>). Nothing was installed.` |
| self-check | `Cyber <v> failed its self-check: <its line>. Nothing was installed.` / `Cyber <v> didn't finish its self-check in 20 seconds. Nothing was installed.` |
| quit answered no | `Quit Cyber, then run this again.` |
| still open after 10 s, or quit refused | `Cyber is still open. Quit it, then run this again.` |
| a question with no terminal | `Cyber is open; quit it, then run this again.` (quit) / `Going back to <v> needs a yes; run this in a terminal.` (downgrade) / `Cyber.app in /Applications wasn't installed by cyber app install; run with --replace to replace it.` (replace) |

A failed swap prints `Couldn't put Cyber <v> in place (<error>). Nothing was changed.` A repair by `recover` prints `Finished an interrupted Cyber <v> change.` or `Cleared an interrupted Cyber <v> change; the installed app was not changed.` before the command goes on. When the engine on `PATH` has a lower contract, the tell is `The cyber on PATH is older than the app's engine (contract <a>, the app's is <b>); update it from the app's Install step.`

Success lines go to stdout: `Cyber <v> installed.`, `Cyber <v> is back; <newer> was removed.` (rollback), `Cyber.app, its previous copy and its record were removed. The cyber command on PATH stays.` (uninstall), `The record and previous copy were removed; Homebrew's Cyber.app stays.` (`uninstall --forget`).

`status` prints one `label: value` line each for `app`, `owner`, `signature`, `previous`, `journal` and `engine on PATH`, in that order, for example `engine on PATH: 1.1.0, contract 8 (the app's engine: 1.2.0, contract 9; update it from the app's Install step)`.

### One install or update, step by step

```text
 refuse under an agent marker
 writable   ─ /Applications not writable? stop: "This account can't write
              to /Applications. Run this from an administrator account."
 lock       ─ /Applications/.cyber-staging/lock (shared by every account)
 recover    ─ finish or undo what the journal says a crash left
 owner      ─ Homebrew? stop
 version    ─ latest or --version; N.N.N; downgrade rule
 download   ─ curl -fL the zip and its .sha256 into a new folder under
              /Applications/.cyber-staging/
 checksum   ─ sha256 matches .sha256
 unpack     ─ the zip holds exactly one directory, Cyber.app, and no link;
              ditto -x -k into .cyber-staging/new/
 trust      ─ codesign --verify --strict --deep -R=<requirement> on
              Cyber.app and on Contents/Helpers/cyber;
              spctl --assess --type execute says Notarized Developer ID;
              Info.plist: dev.cyber.app, version <v>, CyberSelfCheck, and
              CyberOnboardContract read for the next step
 engine     ─ Helpers/cyber --version is <v> (onboard::install's run_version);
              onboard status, with a scratch HOME and CYBER_HOME and
              CLAUDE_CONFIG_DIR and CODEX_HOME unset, as check-bundle.sh does,
              prints engine.contract ≥ CyberOnboardContract
 self-check ─ Contents/MacOS/cyber-app --self-check exits 0 within 20 s
              (killed and failed after that)
 running?   ─ open: ask to quit, send the quit request, wait 10 s
 swap       ─ journal "staged"; atomic swap; journal "swapped"
 archive    ─ old app → <home>/app/previous/Cyber.app; journal "archived"
 record     ─ <home>/app/record.json written; journal removed
 tell       ─ "Cyber <v> installed." and, when the engine on PATH has a
              lower contract than the bundled one, the line that updates it
```

The requirement pins a Developer ID certificate of the team, not merely an Apple-issued one, so an Apple Development certificate of the same team does not pass:

```text
anchor apple generic
  and certificate 1[field.1.2.840.113635.100.6.2.6] exists
  and certificate leaf[field.1.2.840.113635.100.6.1.13] exists
  and certificate leaf[subject.OU] = "CAW7D69X8Q"
```

A download with `curl` carries no quarantine attribute, so macOS does not check the app itself when it first opens. On this path, `spctl` in the trust step is the only notarisation check, and it may ask Apple about the ticket.

Every stop before the swap leaves the installed app as it was and deletes the staging folder.

**The swap.** The new app is staged at `/Applications/.cyber-staging/new/Cyber.app`, on the same volume as `/Applications/Cyber.app`. When an app is already installed, one `renamex_np(…, RENAME_SWAP)` call exchanges the two in a single step. Afterwards `/Applications/Cyber.app` is the new app and the staging path holds the old one. When no app is installed, a plain rename puts it in place. There is never a moment with no app.

**The journal** is `/Applications/.cyber-staging/journal.json`, written with `util::write_atomic`:

```json
{"format": 1, "phase": "staged", "version": "1.2.0",
 "staged": "/Applications/.cyber-staging/new/Cyber.app",
 "archive": "/Users/you/.cyber/app/previous/Cyber.app",
 "new_binary_sha256": "<hex>", "old_binary_sha256": "<hex or null>",
 "new_ours": true, "asset": "Cyber-1.2.0-aarch64-apple-darwin.zip",
 "asset_sha256": "<hex or null>",
 "old_ours": true, "old_version": "1.1.0", "home": "/Users/you/.cyber"}
```

`phase` is `staged`, `swapped` or `archived`. `new_ours`, `asset` and `asset_sha256` carry what the record will hold, so `recover` can write it; `archive` is null for a rollback, whose replaced app is deleted, not archived. `old_ours` is whether the replaced app passed the team requirement. `old_version` and `old_binary_sha256` are null when there was no old app or its version is unknown. A crash can land between a step and the journal write that records it, so `recover` never trusts the phase alone: it first hashes `/Applications/Cyber.app/Contents/MacOS/cyber-app` and compares it with the two hashes. `recover` runs at the start of `install`, `update`, `rollback` and `uninstall`, never in `status`.

| Journal | What is at `/Applications/Cyber.app` | What `recover` does |
|---|---|---|
| none | — | deletes stray `.cyber-staging/new` folders and `previous.partial` |
| `staged` | the old app (or none) | the swap never ran: deletes the staging folder |
| `staged` or `swapped` | the new app | the swap ran: archives the app at the staging path, unless the archive already holds the old app's hash; then writes the record |
| `archived` | the new app | writes the record, removes the journal |
| any | neither hash | stops with `Cyber.app changed while a cyber app command was unfinished. Nothing was changed; run cyber app status.` and exits 1 |

A journal whose `home` is not this home belongs to another account or `CYBER_HOME`. `recover` does not touch it, and the command stops with `A cyber app command from another account or home (<home>) did not finish. Run cyber app status there first.` and exits 1.

**The previous copy** lives in the home at `<home>/app/previous/Cyber.app`, so Spotlight and Launchpad do not offer two Cyber apps. The archive step deletes the old previous copy first. It then renames the swapped-out app into place, or, when the home is on another volume, copies it with `ditto` to `previous.partial` and renames that into place. A `.partial` is never mistaken for a copy.

**The lock** is `/Applications/.cyber-staging/lock`, made with exclusive create, holding `{"pid": <n>, "home": "<home>", "at": "<RFC 3339 time>"}`. It is its own small lock in `app_install`, not the loadouts lock, which works by file age. A lock is stale when `/bin/ps -p <pid>` finds no such process (this works across accounts, where `kill(pid, 0)` returns `EPERM`), or when it is more than an hour old. A stale lock is removed and taken. While a live run holds it, the command prints `Another cyber app command is running (pid <n>). Try again when it ends.` and exits 1. `.cyber-staging` is created with mode `0775`, and it inherits the `admin` group from `/Applications`. The lock and the journal are written with mode `0664`, so every administrator account can take them over. The writable check on `/Applications` (`access(W_OK)`) runs before the lock, so a standard account gets the specified line, not an error about the lock.

**The record**, `<home>/app/record.json`, mode `0600`, is written with `util::write_atomic`:

```json
{"format": 1, "version": "1.2.0", "path": "/Applications/Cyber.app",
 "asset": "Cyber-1.2.0-aarch64-apple-darwin.zip",
 "asset_sha256": "<64 lower-case hex>", "binary_sha256": "<64 lower-case hex>",
 "team": "CAW7D69X8Q", "previous": {"version": "1.1.0", "ours": true}}
```

`path` is absolute. `asset` is a file name, not a URL; it and `asset_sha256` are null after a rollback. `previous` is null when no copy is kept, and `previous.version` is null when that copy's version is unknown. It is its own file, not a key in `install.json`, because `install.sh` rewrites `install.json` whole.

**`rollback`** first copies the previous copy into `.cyber-staging/new/Cyber.app` with `ditto`, because the home may be on another volume and the swap needs both on one, then swaps it in with the same journal, and deletes the app it replaces, so a second `rollback` prints `There is no previous Cyber to go back to.` and exits 1. When `previous.ours` is true, the full trust, engine and self-check steps run on it first. When it is false (an app nobody owned, such as a hand-installed 1.0.0), none of those can pass. Instead it is restored after a yes, `Put back Cyber <v>, which was on this Mac before cyber app install replaced it? It is not a release cyber app can check. [y/N]`, and its record is removed, so its owner is Nobody again. After a rollback to an owned copy, the record has that copy's `version` and `binary_sha256`, `asset` and `asset_sha256` null, and `previous` null.

**`uninstall`** while Cyber is open asks to quit it, as an install does.

### The self-check

`cyber-app --self-check` is a new hidden mode of the app, handled at the top of `run()` before `rune::prewarm_gpu()`. It checks what the app needs and what a broken build would lack:

*   every font compiled into the app (`include_bytes!` in `app/cyber-app/src/lib.rs`) parses with the font parser the app's text layer uses;
*   every icon compiled in (`include_str!` in `app/cyber-app/src/ui/icons.rs`) parses as SVG;
*   `Info.plist` names `dev.cyber.app`, `CyberOnboardContract` equal to the app's `ONBOARD_CONTRACT`, and `CyberSelfCheck`. It does not compare the version: pull-request bundles are built as `0.0.0-pr`, and the CLI's trust step already checks the version against the release;
*   `Contents/Resources/Cyber.icns` starts with `icns`;
*   `Contents/Helpers/cyber` exists, and is executable, checked separately so each has its own message.

Fonts are parsed with `skrifa` and icons with `usvg`, added as direct dependencies of `cyber-app` at the versions `app/Cargo.lock` already pins through Rune, so no new code is compiled. `Info.plist` is read with `/usr/bin/plutil -extract <key> raw`. It opens no window, makes no network connection, reads nothing from the home and writes nothing. On success it prints `self-check ok: <f> fonts, <i> icons, contract <n>` and exits 0. Otherwise it prints one of these and exits 1:

*   `self-check failed: font <file> does not parse`
*   `self-check failed: icon <name> does not parse`
*   `self-check failed: Info.plist <key> is <found>, expected <want>` (or `has no <key>`)
*   `self-check failed: Cyber.icns is not an icns file`
*   `self-check failed: no engine at Contents/Helpers/cyber`
*   `self-check failed: Contents/Helpers/cyber is not executable`

`bundle.sh` writes the two new keys: `CyberOnboardContract`, read from `ONBOARD_CONTRACT` in the source it builds, and `CyberSelfCheck` = `1`. `check-bundle.sh` then reads the contract from the bundle's `Info.plist`, not from the checkout, so a check of an older zip on a newer checkout is still right.

### What the engine and the app already do, and keep doing

*   The engine on `PATH` is not touched by any `cyber app` command. Welcome's Install step and Home's **Update engine** already replace an older engine that `install.json` records with the bundled one, and print `brew upgrade cyber` for a Homebrew one. After an update, the app's Needs you already names the gap; `cyber app status` and a new `app` row in `cyber doctor` (pull request 4) name it too, by contract.
*   Hooks name the stable engine path, never the bundle, so swapping the app breaks no hook.
*   The app still opens no network connection. All downloads are the CLI's, run by the person.

### New programs Cyber starts, and a third way data leaves

The security page says Cyber's own code makes no network calls and that data leaves the machine through only two kinds of child process: the model command and `git` fetching a pack ([security.md](../site/src/security.md)). `cyber app install` and `cyber app update` add a third: the system `curl`, fetching the release's redirect and files from `github.com`. It sends no data from the home, only the request a browser would send for the same URL, and it runs only when the person runs one of those two commands. `spctl` may also ask Apple about the app's notarisation ticket. Cyber still has no HTTP client among its dependencies (`crates/cyber/tests/network_crates.rs` keeps passing).

[`docs/is-it-safe.md`](../is-it-safe.md) is the inventory of every program Cyber starts, and `crates/cyber/tests/is_it_safe.rs` fails for one it does not list. It gains `curl`, `codesign`, `spctl`, `plutil`, `ditto`, `osascript`, `ps` and `sysctl`, by bare name in backticks as the test matches them, and `127.0.0.1` among the hosts, because `fetch.rs` names it for tests. Each is started by an absolute path in `app_install`'s one `Tools` implementation, so the page also names that source file. The page's lines that say `curl` runs "in `install.sh` only" and that Cyber "never checks for updates" change to say that `cyber app install` and `update` fetch a release when the person runs them, and nothing checks on its own.

This is a change to the security model, so `is-it-safe.md`, the security page, the architecture page and this doc name it together.

### `install.sh --app`

Today it is accepted and does nothing. After this design it installs the CLI as now, then runs `cyber app install` with the new binary, passing `--version` when `CYBER_VERSION` is set and keeping `CYBER_BASE_URL` in the environment. When `/dev/tty` can be opened, it runs the command with stdin from `/dev/tty`, so a `curl … | sh -s -- --app` install can still ask its questions. Otherwise the command runs without a terminal and stops at any question. A refused or failed app step prints `install.sh: the CLI is installed; the app was not (see above). Run cyber app install to try again.` and `install.sh` still exits 0, because the CLI it was asked for is in place. On Linux, `--app` prints `install.sh: Cyber.app is for macOS; installed the CLI only.` and installs the CLI.

## Alternatives Considered

### Homebrew cask only, no `cyber app` commands

*   **Pros**: Homebrew already downloads, checks the sha256, swaps the app and records it. No new CLI commands, no journal, no rollback code.
*   **Cons**: People without Homebrew are back to a browser download. No rollback (`brew` keeps no previous app). Nothing in Cyber can tell the person the app is out of date.
*   **Reason for Rejection**: Rejected by author: the project already promises `cyber app install` (desktop.md, cyber-1.0.md), and a Mac without Homebrew is common among the people the app is for.

### An in-app updater (a Sparkle-style update check)

*   **Pros**: Updates find the person; nobody has to remember a command.
*   **Cons**: The app would open a network connection, which desktop.md rules out ("Not online"). It needs a signed feed, a second key to guard, and an update UI.
*   **Reason for Rejection**: Rejected by author: out of scope here. An opt-in check can be designed later on top of `cyber app update`, which it would call.

### Trust the checksum beside the zip (app-download.md as accepted)

*   **Pros**: Simple, works without a Developer ID, the same as `install.sh`.
*   **Cons**: The `.sha256` comes from the same release page as the zip. Whoever can replace one can replace the other, so it catches a broken download and nothing else.
*   **Reason for Rejection**: Rejected by author: there is a Developer ID now, and a check pinned to its team is the only one that says the app is ours. The checksum stays, for broken downloads.

### One universal zip instead of one per chip

*   **Pros**: One asset, one notarisation, one cask URL.
*   **Cons**: About twice the download for everyone; every Apple-silicon Mac carries Intel code it never runs.
*   **Reason for Rejection**: Rejected by author: two zips keep each download small; the notarise script runs once per zip.

### Apple silicon only

*   **Pros**: One build, no untested Intel app.
*   **Cons**: Intel Macs get the CLI only.
*   **Reason for Rejection**: Rejected by author: Intel Macs are still in use, and the CLI already ships for them.

### Install into `~/Applications`, or `/Applications` with a fallback

*   **Pros**: Always writable, no admin rights needed.
*   **Cons**: Two copies can exist (the cask's, or one dragged in by hand, in `/Applications`), and Spotlight may open the wrong one. A fallback doubles the paths every command and test must handle.
*   **Reason for Rejection**: Rejected by author: one place per Mac, the same as the cask.

### Make signing by hand the only path

*   **Pros**: The Developer ID key never leaves the maintainer's Mac.
*   **Cons**: #419 already lets the release job notarise when the secrets are set, and removing that would undo merged work. A release would always wait for the maintainer.
*   **Reason for Rejection**: Rejected by author: the design keeps #419's two paths and leaves the choice of secrets to the owner.

### Lighter update checks (signature only, or self-check without rollback)

*   **Pros**: Less code and fewer tests.
*   **Cons**: Signature only misses a bundle that crashes on open. A self-check misses a fault that shows only with a window on a given Mac. Neither lets the person undo.
*   **Reason for Rejection**: Rejected by author: an update must be safe to take without reading the release notes first, so all three protections are kept.

### Keep the previous app next to the new one in `/Applications`

*   **Pros**: The rename stays on one volume, always.
*   **Cons**: Spotlight, Launchpad and the Dock see two Cyber apps, and a person can open the old one by mistake.
*   **Reason for Rejection**: Rejected by author: the previous copy goes in the home, with a copy fallback across volumes.

### Refuse, or replace without asking, an app nobody recorded

*   **Pros**: Refusing never touches someone's own build. Replacing without asking makes the move from 1.0.0 one step.
*   **Cons**: Refusing makes everyone who installed 1.0.0 by hand move it to the Trash first. Replacing without asking can swap out a developer's own build without a word.
*   **Reason for Rejection**: Rejected by author: ask, show the version found, and keep the replaced app for rollback.

## Non-Functional Requirements

*   **Security.** Trust comes from the code signature, pinned to team `CAW7D69X8Q`, and Gatekeeper's notarisation check; the checksum only catches a broken download. The commands that change the Mac refuse to run under an agent marker. The `cyber app` commands read no secret. Signing secrets exist only where #419 put them: in the repository's secrets if the owner adds them, otherwise in the maintainer's keychain and key file.
*   **Rollback.** Every update keeps the previous app for one `cyber app rollback`. A crash mid-swap is repaired by the next `cyber app` command.
*   **Risks.**
    *   *The Intel app is untested.* CI runs the Intel bundle's `--self-check` under Rosetta on every app pull request, but that cannot show a drawing fault. The first Intel release needs one run on a real Intel Mac before its cask goes in the tap. A failing Intel row ships the CLI and the Apple-silicon app without a cask.
    *   *A revoked or replaced certificate* makes every installed CLI refuse updates until a CLI with the new team ships. Accepted: that is the point of pinning.
    *   *Until the secrets are set, a release has no notarised app until the maintainer runs `notarise.sh` by hand.* The installers then say "not notarised yet" and install nothing; CONTRIBUTING's release steps make the manual run the step after the tag.

## Detailed Implementation Plan

Five pull requests, in this order. Each one builds, passes the checks on its own, and is useful without the next.

1.  **docs: the install and update design.** This document, as `docs/designs/app-install.md`.
2.  **app: a headless self-check.** `--self-check` and its use in `check-bundle.sh`.
3.  **release: the Intel app and the cask for both chips.** The release job's matrix, the self-check in `notarise.sh`, the cask template and `release.sh`. Merge after 2, because the checks run the self-check.
4.  **cli: `cyber app install`, `update`, `rollback`, `status` and `uninstall`.** Its tests use fake tools, so it builds and tests on its own. But nothing can be installed with it until a notarised release built after pull request 2 exists. Merge after 2, so that a release tagged after both can be installed.
5.  **install: `install.sh --app` and the docs.** Merge after 3 and 4.

### Target Files to Create/Modify

#### Pull request 1: design

##### `docs/designs/app-install.md` (Create)

*   **Type / Scope**: Design doc.
*   **Proposed Changes**: This draft, with Status "accepted" once reviewed.

##### `docs/designs/app-download.md` (Modify)

*   **Type / Scope**: Design doc.
*   **Proposed Changes**: Status becomes "replaced by [app-install.md](app-install.md)"; the signing-order section stays, because welcome-rebuild.md links to it, with one line saying that notarising is now `app/scripts/notarise.sh`.

##### `docs/designs/desktop.md` (Modify)

*   **Type / Scope**: Design doc.
*   **Proposed Changes**: The Updates section and the Release row of the stages table point at app-install.md; "`~/Applications`" wherever it implies the CLI's target becomes `/Applications`.

##### `docs/designs/README.md` (Modify)

*   **Type / Scope**: Design index.
*   **Proposed Changes**: One line for app-install.md under the 1.0 children.

#### Pull request 2: the self-check

##### `app/cyber-app/src/self_check.rs` (Create)

*   **Type / Scope**: Rust module in the app.
*   **Proposed Changes**: `pub fn run(bundle: &Path) -> Result<String, String>`, doing the checks listed in "The self-check": the compiled-in fonts parse, the compiled-in icons parse as SVG, the `Info.plist` keys, `Cyber.icns`, and the helper (found with `run::bundled_engine`). `Ok` carries `self-check ok: <f> fonts, <i> icons, contract <n>`. `Err` carries the first failure.

##### `app/cyber-app/src/lib.rs` (Modify)

*   **Type / Scope**: The app's entry point.
*   **Proposed Changes**: At the top of `run()`, before `rune::prewarm_gpu()`: when the only argument is `--self-check`, take the bundle as the executable's `../..`, call `self_check::run`, print its line, and exit 0 or 1. Add `pub mod self_check;`.

##### `app/cyber-app/tests/self_check.rs` (Create)

*   **Type / Scope**: Integration test.
*   **Proposed Changes**: Calls `self_check::run` on a temporary bundle laid out like `bundle.sh`'s, with a fake executable helper and a minimal `Info.plist` and `Cyber.icns` (the test runs on macOS, where `plutil` exists). It passes, and it fails with the matching message when: the helper is missing; the helper is not executable; `CyberOnboardContract` differs from `ONBOARD_CONTRACT`; `CyberSelfCheck` is missing; `Cyber.icns` is not an icns. Each failure matches its line from "The self-check".

##### `app/scripts/bundle.sh` (Modify)

*   **Type / Scope**: Bundle build.
*   **Proposed Changes**: Exports `MACOSX_DEPLOYMENT_TARGET=11.0` for the engine and app builds. Writes `LSMinimumSystemVersion` `11.0`, `CyberOnboardContract` (read from `ONBOARD_CONTRACT` in `app/cyber-app/src/onboard.rs`, the same way `check-bundle.sh` reads it today), and `CyberSelfCheck` `1` into `Info.plist`.

##### `app/scripts/check-bundle.sh` (Modify)

*   **Type / Scope**: Bundle check.
*   **Proposed Changes**: Reads the app's contract from the bundle's `CyberOnboardContract`, no longer from the checkout. Checks that `otool -l` shows `minos 11.0` for `cyber-app` and for the helper. Runs `Contents/MacOS/cyber-app --self-check`, killing it after 20 s, and fails on a non-zero exit or a timeout. For an `x86_64` bundle on an Apple-silicon Mac, it runs the self-check and the helper under `arch -x86_64`.

##### `CHANGELOG.md` (Modify)

*   **Proposed Changes**: One Unreleased line: the app has a self-check, and the bundle carries its contract and minimum macOS.

#### Pull request 3: the Intel app and the cask for both chips

##### `.github/workflows/release.yml` (Modify)

*   **Type / Scope**: CI.
*   **Proposed Changes**: The `app` job gets a matrix over `aarch64-apple-darwin` and `x86_64-apple-darwin`, with `fail-fast: false`, both on the Apple-silicon runner (Rust cross-compiles to `x86_64-apple-darwin`; both toolchain steps add the target). Each row builds with `bundle.sh <v> <t>`, installs Rosetta for the Intel row (`softwareupdate --install-rosetta --agree-to-license`), runs the existing zip checks and `check-bundle.sh`, and notarises with `notarise.sh` under #419's conditions. Artifacts are named `dist-app-<t>`. `publish` runs when `macos` and `linux` succeeded, whatever the app rows did (`if: always() && needs.macos.result == 'success' && needs.linux.result == 'success'`), and attaches the app zips that exist. Its release notes name both chips, and say which app zips are missing when a row failed.

##### `.github/workflows/app.yml` (Modify)

*   **Type / Scope**: CI on pull requests.
*   **Proposed Changes**: The bundle job adds the `x86_64-apple-darwin` target to both toolchain steps, installs Rosetta, builds the Intel bundle and runs `check-bundle.sh` on it, so an Intel break shows up before a tag.

##### `app/scripts/notarise.sh` (Modify)

*   **Type / Scope**: The existing notarising script.
*   **Proposed Changes**: After it writes the zip, it runs `check-bundle.sh` on that zip (the self-check and the engine contract on the notarised bundle), under `arch -x86_64` for an Intel zip on an Apple-silicon Mac.

##### `packaging/homebrew/cyber.cask.rb.in` (Modify)

*   **Type / Scope**: Cask template.
*   **Proposed Changes**: `arch arm: "aarch64-apple-darwin", intel: "x86_64-apple-darwin"` and `sha256 arm: "@SHA_ARM@", intel: "@SHA_INTEL@"`; `depends_on arch: :arm64` removed; the rest as #419 wrote it.

##### `scripts/release.sh` (Modify)

*   **Type / Scope**: Release helper.
*   **Proposed Changes**: Fills both checksums, and writes the cask only when both plain-named zips and their `.sha256` files are in the dist folder; otherwise it says which is missing and writes none.

##### `docs/site/src/install.md` and `app/README.md` (Modify)

*   **Proposed Changes**: The zip names per chip; the cask for both chips; the manual notarising steps, with the same script.

##### `CONTRIBUTING.md` (Modify)

*   **Type / Scope**: Release steps.
*   **Proposed Changes**: After the tag, when the release has no plain-named zips, from a checkout at the tag (`release.sh --no-build` checks the CHANGELOG and the workspace version): download the two app artifacts, run `notarise.sh` once per zip, run `release.sh <v> --no-build` for the cask, upload, copy the cask to the tap, and install it on a Mac account that has never run Cyber before announcing. `app/README.md` and `install.md` must not name the removed `app/cyber-app` path that `crates/cyber/tests/docs_current.rs` rejects in docs.

##### `CHANGELOG.md` (Modify)

*   **Proposed Changes**: One Unreleased line: the app is built for Intel too, and its cask covers both chips.

#### Pull request 4: the `cyber app` commands

##### `crates/cyber-core/src/app_install.rs` and `crates/cyber-core/src/app_install/` (Create)

*   **Type / Scope**: Rust library module. It is compiled and unit-tested on every platform, because all system calls go through the `Tools` trait, and it acts only when the CLI runs it on macOS.
*   **Proposed Changes**:
    *   `app_install.rs`: `pub struct Paths { apps: PathBuf, home: PathBuf, brew_prefixes: Vec<PathBuf> }`. The CLI passes `/Applications`, the home and the Homebrew prefixes; tests pass temporary folders. There is no environment override for the apps folder. `pub enum Owner { Homebrew, ThisHome(Record), OtherHome(String), Nobody(Option<String>), Missing }`, with the found version in the string. `pub fn owner(paths, tools) -> Owner`. `install`, `update`, `rollback`, `uninstall(forget)`, `status` and `recover`, each taking `&Paths`, `&dyn Tools` and an `Answer` callback for the questions (the CLI asks on a terminal, or answers no without one).
    *   `app_install/tools.rs`: `pub trait Tools` with one method per program: `curl_head`, `curl_get`, `ditto_unpack`, `codesign_verify(path, requirement)`, `spctl_assess`, `plist_read`, `run_engine_version` (reuses `onboard::install`'s `run_version`, made `pub(crate)`), `run_engine_status`, `self_check(timeout)`, `running(path)`, `process_alive(pid)`, `quit_app`, `is_arm64`, `swap(a, b)`, `rename(a, b)` (which a fake can fail with `EXDEV` to test the cross-volume archive on any platform) and `copy_tree(a, b)` (`ditto` on macOS). The real implementation, `SystemTools`, is compiled only on macOS (`#[cfg(target_os = "macos")]`). It starts each program by absolute path. `swap` calls `libc::renamex_np(…, libc::RENAME_SWAP)` in an `unsafe` block with a `// SAFETY:` line, the one comment the no-comments rule allows.
    *   `app_install/fetch.rs`: the URLs, the `N.N.N` check, the latest lookup and the downgrade rule, the asset names, the `--proto` choice, and the `CYBER_BASE_URL` folder layout.
    *   `app_install/trust.rs`: `REQUIREMENT` (the Developer ID requirement above), the check that the zip holds exactly one real `Cyber.app` directory, and the trust, engine and self-check steps in order. The engine's environment is set up as `check-bundle.sh` does it: a scratch `HOME` and `CYBER_HOME`, with `CLAUDE_CONFIG_DIR` and `CODEX_HOME` removed.
    *   `app_install/swap.rs`: the staging folder (mode `0775`), the journal and its `recover` table (hash first), the archive with its `.partial`, and the lock as specified (its own, not the loadouts lock).
    *   `app_install/record.rs`: `record.json`, as specified, written with `util::write_atomic`, `util::sha256` and `util::hex`, with the folder made by `perms::create_private_dir`.
    *   Homebrew prefixes: `$HOMEBREW_PREFIX` when set, then the prefixes of `onboard::install`'s `HOMEBREW_BINS`.
    *   Unit tests, with fake tools and temporary folders, on every platform: each row of the owner table; each refusal before the swap (no write access, checksum, zip shape, requirement, `spctl`, bundle id, version, missing `CyberSelfCheck`, contract, self-check failure and timeout, not notarised, older than supported, bad version string, downgrade without `--version`, downgrade with `--version` and a no), each leaving the installed app as it was and no staging folder; the open app (a no, no terminal, a refused quit, still open after 10 s, and a yes that quits it); `update` to the same version; each `recover` row, by stopping a run after each phase; the cross-volume archive, with a leftover `.partial`; `rollback` of an owned previous copy (checked) and of a not-owned one (asked, unchecked, record removed), and a second `rollback`; `uninstall` and `uninstall --forget`; a held lock, a lock whose process is gone and a lock over an hour old; a journal from another home; `recover` with the apps already swapped but the journal still `staged`; `install` when this home owns the app; `uninstall` and `rollback` for another home's app; the record's `0600` mode and its JSON shape.

##### `crates/cyber-core/src/lib.rs` (Modify)

*   **Proposed Changes**: `pub mod app_install;`.

##### `crates/cyber/src/cmd/app.rs` (Create)

*   **Type / Scope**: CLI command, compiled on every platform.
*   **Proposed Changes**: `cyber app install [--version <v>] [--replace]`, `update [--version <v>]`, `rollback`, `status`, `uninstall [--forget]`, with help in `#[command(about = …)]` and `#[arg(help = …)]`. Off macOS, every subcommand prints the macOS-only line and exits 1, so no code is dead on Linux. On macOS it builds `Paths` and `SystemTools`, checks `accept::agent_marker` for the four writing subcommands, asks questions only on a terminal, and prints the exact lines the Technical Plan gives. Download progress goes to stderr, results to stdout.

##### `crates/cyber/src/cmd/mod.rs` and `crates/cyber/src/main.rs` (Modify)

*   **Proposed Changes**: Register `App` as a subcommand, and add `"app"` to an entry of `GROUPS` (`main.rs`), which a test requires of every subcommand.

##### `crates/cyber-core/src/doctor.rs` (Modify)

*   **Type / Scope**: Doctor. This is a new row; nothing in doctor looks at the app today.
*   **Proposed Changes**: On macOS, when `/Applications/Cyber.app` exists, an `app` row with its version and owner, a warning when `record.json`'s checksum no longer matches, a warning when a journal is unfinished, and a note when this engine's own contract (`onboard::state::CONTRACT`, since doctor is the engine on `PATH` that runs it) is lower than the app's `CyberOnboardContract`.

##### `crates/cyber/tests/app_cli.rs` (Create)

*   **Type / Scope**: CLI integration test, with no file-level `cfg`. Each test carries its own.
*   **Proposed Changes**: On macOS (`#[cfg(target_os = "macos")]`): under an agent marker, `install`, `update`, `rollback` and `uninstall` are refused and change nothing, and `status` runs; `install --version x.y` is refused as not a version. Off macOS (`#[cfg(not(target_os = "macos"))]`): every subcommand exits 1 with the macOS-only line. On both: `cyber app --help` lists the five subcommands.

##### `docs/is-it-safe.md` (Modify)

*   **Type / Scope**: The inventory that `crates/cyber/tests/is_it_safe.rs` enforces.
*   **Proposed Changes**: The eight programs and the source file that starts them; the corrected lines about `curl` and update checks.

##### `docs/site/src/security.md` and `docs/site/src/architecture.md` (Modify)

*   **Type / Scope**: The security model.
*   **Proposed Changes**: The third child process, as in "New programs Cyber starts"; that `spctl` may contact Apple; and that a `curl` download carries no quarantine, so `spctl` is the notarisation check on this path.

##### `docs/site/src/commands.md` (Modify)

*   **Proposed Changes**: The `cyber app` section.

##### `CHANGELOG.md` (Modify)

*   **Proposed Changes**: One Unreleased line for the five commands.

#### Pull request 5: `install.sh --app` and the docs

##### `install.sh` (Modify)

*   **Type / Scope**: The CLI installer.
*   **Proposed Changes**: As "`install.sh --app`" in the Technical Plan: `cyber app install` with `--version` from `CYBER_VERSION` when set, `CYBER_BASE_URL` passed through, stdin from `/dev/tty` when it opens, the exact line on a refused or failed app step, exit 0 when the CLI installed, and the macOS-only line on Linux. The usage line and the header comment say so.

##### `docs/site/src/install.md` (Modify)

*   **Proposed Changes**: "The desktop app" section: `brew install --cask vanitascaesar1/tap/cyber`, or `cyber app install`, or `install.sh --app`; how to update and roll back; the Gatekeeper "Open Anyway" steps removed.

##### `README.md` (Modify)

*   **Proposed Changes**: The install lines for the app, honest about Intel being new.

##### `ROADMAP.md` (Modify)

*   **Proposed Changes**: Item 4: the app notarised, the cask and `cyber app install` marked built.

##### `CHANGELOG.md` (Modify)

*   **Proposed Changes**: One Unreleased line for `install.sh --app`.

### Verification Plan

*   **Compilation/Build**: at the root `cargo build --workspace --locked`; in `app/` `cargo build --locked`; `app/scripts/bundle.sh <v> aarch64-apple-darwin` and `… x86_64-apple-darwin`.
*   **Unit Tests**: at the root `cargo test --workspace --locked` (the `app_install` unit tests, `app_cli.rs`, `docs_current.rs`, `network_crates.rs`, `no_comments.rs`); in `app/` `cargo test --workspace --locked` (`self_check.rs`).
*   **Static Analysis & Linting**: `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` in both workspaces; `shellcheck` on `notarise.sh`, `check-bundle.sh`, `bundle.sh` and `install.sh` if the repo runs it.
*   **Bundle**: `app/scripts/check-bundle.sh` on both zips, the Intel one under Rosetta.
*   **E2E, by hand, before the first notarised release is announced**: on this Mac with a scratch `CYBER_HOME` and `CYBER_BASE_URL` pointing at a folder with the notarised zips: `cyber app install` over a hand-installed 1.0.0 (answer yes), `status`, `update --version <next>`, `rollback`, `uninstall`. Then `brew install --cask` from a local tap checkout on a Mac account that has never run Cyber. Then the Intel zip on a real Intel Mac, opened once.
