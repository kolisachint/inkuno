# Releasing Inkuno

Releases ship macOS + Linux downloads. There are two paths: the **label gate**
(merge a labeled PR) and **manual preparation** with `scripts/release.sh` —
required for the first release, `0.0.1`. Both end in `release-native.yml`,
which builds the artifacts and publishes only after every download verifies.

> **Naming seam.** New pipeline files use `inkuno` names. Any remaining
> old-name asset strings (bundle names, artifact files, packaging
> directories) are the rename crew's lane and are intentionally untouched
> here. Docs carry the new name except one upstream-origin credit line per
> file (README, ARCHITECTURE, user-guide introduction).

## Label-gated releases

Merge a PR into `main` with exactly one of `rust:patch`, `rust:minor` or
`rust:major`. The gate (`release-gate.yml`) reads the current `crates/inkuno/Cargo.toml`
version, applies the semver bump, commits `crates/inkuno/Cargo.toml` + `Cargo.lock`, tags
`main` as `vX.Y.Z`, creates a **draft** release with generated notes, then
calls `release-native.yml` with the tag. Anything else — no label, two
labels, or an unlabeled merge — is a no-op with a summary line.

- With no previous version tag the gate stops: the first release is manual
  (below). It never creates `0.0.1`.
- If `main` is protected and the push is rejected, the gate pushes a
  `chore: release X.Y.Z` branch and opens a PR instead. Label that PR with the
  same `rust:*` label and merge it; the gate tags the existing bump rather
  than bumping twice. Never push tags by hand.
- Never move a released tag to fix application code. Use a new version.

### Author notes: the `### My take` section

Every release notes draft has three sections:

- **Highlights** — written by the PR author. Add a `### My take` section to
  the PR body describing the change from the user's point of view. The gate
  copies that section verbatim; without it the notes say so.
- **Credits** — author plus commit contributors, collected via `gh`.
- **Changes** — commit subjects since the previous tag.

## Manual releases, including the first 0.0.1

### Prerequisites

Bash, Cargo, Git and GitHub CLI with repository write access. Run from a clean
tracked working tree on `main`, synchronized with `origin/main`, with green
application CI. By default `gh` targets the Inkuno repository
(`kolisachint/inkuno`). Set `INKUNO_REPO` (or edit `REPO` in the script) to
aim elsewhere.
Python 3.11 or newer runs the publication gate on the GitHub runner; the
preparation script itself uses Bash.

Merge the new release scripts and workflows into `main` before making the
first release with this process. `release-native.yml` must be available on the
default branch and on `main`; the tag being built must contain
`scripts/publish-release.py`. Older tags without these files cannot use this
pipeline unchanged.

### Prepare and publish

```bash
# Safe local rehearsal, on any clean branch. Never tags, pushes or contacts GitHub.
# Cargo runs offline: dependencies must already be cached.
DRY_RUN=1 scripts/release.sh X.Y.Z

# First release, then every manual release: from synchronized main.
scripts/release.sh 0.0.1

# Later manual releases (the gate normally handles these).
scripts/release.sh X.Y.Z

# Optional: supply the exact release notes in a local file.
scripts/release.sh X.Y.Z /path/to/notes.md
```

Notes come from the matching changelog section when present, otherwise from
commit subjects since the previous tag. A first release without previous tags
is supported. A supplied notes file takes precedence.

Simulation restores `crates/inkuno/Cargo.toml` and `Cargo.lock` on success, test failure or
interruption. Normal preparation also restores an uncommitted bump if it
fails. Once a version commit has succeeded, it is retained for recovery; the
script does not rewrite committed history.

The local script returns after the workflow has been dispatched, **before
publication finishes**. Follow **Actions → Native release**, or use:

```bash
gh run list --workflow release-native.yml
gh run watch RUN_ID --exit-status
```

The orchestrator validates the numeric `vX.Y.Z` tag, its manifest version and
the draft state. Reusable packaging jobs produce artifacts in that workflow run
without changing a release. The final job runs only after every required job
succeeds, rejects missing, empty or unexpected files, generates `SHA256SUMS`,
uploads the macOS DMG and Linux archive to the draft and checks their exact
names and sizes remotely. Only then does it publish. Remote byte content is
not independently downloaded and rehashed by this gate.

## Recover without a new version

If local preparation stopped after committing or tagging, inspect its error
and use:

```bash
RESUME=1 scripts/release.sh X.Y.Z
```

This requires the existing local tag, a checkout still carrying that version
and a non-divergent `main`. It preserves the tag and existing draft notes,
finishes any missing push/draft step and dispatches the workflow again. A
public release is refused before local mutation. Authentication or API failure
is an error, not evidence that a release is absent.

If preparation finished and only a build or upload failed, fix the environment
or transient issue and **Re-run failed jobs** in the same Actions run. Release jobs upload the compiled binary as a `Cargo.lock`-keyed workflow artifact right after building, so a re-run whose build already succeeded restores that binary and skips recompiling while still re-running test and packaging.
Successfully uploaded workflow artifacts are retained for seven days. Once
they expire, rerun all jobs, or dispatch a fresh complete build:

```bash
gh workflow run release-native.yml --ref main -f tag=vX.Y.Z
```

Runs for the same tag are serialized. Each fresh run downloads only its own
packaging artifacts. A failed upload can be retried against the draft; all
expected assets are replaced and checked before publication. Unexpected stale
release assets must be reviewed and removed explicitly before retrying. The
workflow refuses to overwrite a release that is already public.

Old public releases can still be inspected and downloaded normally; this
workflow intentionally does not rebuild or overwrite them.

## Build packages without publishing

```bash
gh workflow run release-binaries.yml --ref main -f tag=develop
```

Standalone packaging workflows leave their output in Actions artifacts. They
neither attach files to a release nor publish one. `release-binaries.yml` is the
one manual builder (`-f tag=<branch or tag>`); the old `release.yml` built the
same targets as raw archives and was removed as a duplicate. The packaging
workflow runs the macOS `cargo test` gate before bundling, so a red mac test
blocks artifacts and, through `release-native.yml`, publication.

## Dropped from the pipeline

- **Windows** (`windows-latest` in CI, the Windows packaging job): not built
  or published. The `packaging/windows` directory remains for the rename crew.
- **Nightly releases**: removed from `release.yml`; pushes to `main` no
  longer create or update any release.
- **AUR / Arch packaging** (`arch-package.yml`, root `PKGBUILD`, `aur/`):
  removed. No Arch package is built or published; checksums are verified from
  the uploaded macOS + Linux downloads instead of `makepkg`.

## No in-app updater (decided 2026-12-13)

The owner asked for an Update button in place of Settings that downloads the new version and
relaunches. It is not built, because nothing could check that a download is ours:

- The Mac app is signed ad hoc (`scripts/bundle-macos.sh`, no Developer ID, no notarization), so an
  update carries no identity macOS can compare with the running app.
- `SHA256SUMS` sits in the same GitHub release as the files it lists: it catches a broken download,
  not a changed release.
- A file the app downloads itself gets no quarantine flag (the app is not sandboxed), so a
  self-replacing app would skip the one Gatekeeper check a person sees today.
- The iPhone build is an unsigned IPA that the sideloading tool signs (for 7 days with a free Apple
  ID); an app cannot install over itself there.

What would make it safe: updates signed with a key that never sits in the release, such as Sparkle's
EdDSA signature with the private key as a repository secret (the app holds the public key), or a
Developer ID with notarization. Either is the owner's setup to do first.

## Test the release machinery

```bash
bash -n scripts/release.sh
python3 scripts/test-release.py
python3 scripts/test-publish-release.py
```

The first Python suite uses temporary repositories and mocked Cargo/GitHub
tools. The second checks the publication gate, including incomplete builds,
public releases, failed uploads and retry. Neither suite publishes or modifies
the real repository history. **Release checks** runs all three on relevant
pushes and pull requests. Application CI is tiered: fast checks (fmt, check, Clippy,
tests minus the end-to-end session) run on `ubuntu-latest` for every push and
pull request, while the full suite runs on `ubuntu-latest` on `main`, nightly and manual
dispatch. The macOS and iOS checks run in one `apple` job on `macos-26`. The
release workflows keep their own macOS test before any packaging.

These tests exercise orchestration, not a real macOS/Linux build or a live
GitHub workflow. The first hosted run remains necessary to validate runner
dependencies, permissions and packaging end to end.

The explicit dispatch avoids depending on [draft release
events](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows)
or a recursive event generated by `GITHUB_TOKEN`. Publication uses [GitHub
CLI draft editing](https://cli.github.com/manual/gh_release_edit).

## iOS (the owner's iPhone)

The iOS app lives in `ios/` (bundle id `com.inkuno.Inkuno`, iOS 17+, iPhone
only). It ships to one device, the owner's iPhone. It is not part of the macOS
and Linux release, and nothing here touches a GitHub release.

> **Free-team truth.** With a free Personal Team there is no TestFlight or
> App Store. The working path is an owner dev-build via
> `scripts/ios-device.sh` (7-day expiry, re-plug and rebuild weekly). A
> distributable ad-hoc IPA needs a paid Apple Developer Distribution
> certificate — not available yet. The paid path is reserved for a future
> contributor who owns Apple Developer.

### Install on a connected iPhone

Needs Xcode with the iOS platform, `brew install xcodegen`, and an iPhone that
is paired with the Mac, unlocked and trusting it. Create `ios/Local.xcconfig`
(gitignored) with your 10-character team id:

```
DEVELOPMENT_TEAM = ABCDE12345
```

Then, from the repository root:

```bash
scripts/ios-device.sh                          # debug build (default)
scripts/ios-device.sh release
IOS_DEVICE_ID=<udid> scripts/ios-device.sh     # only when several iPhones are connected
```

The script builds the Rust core, generates the project, builds for the device
into `ios/build`, installs with `xcrun devicectl` and launches the app. It stops
with a clear message when the xcconfig is missing or no iPhone is connected.
`DEVELOPER_DIR` defaults to `/Applications/Xcode.app/Contents/Developer`. To list
device ids, run `xcrun devicectl list devices`.

### Unsigned IPA from CI (no Mac build needed)

CI builds the iPhone app for devices in Release, unsigned, with
`scripts/package-ios-ipa.sh`, the same way hoomate does. Nothing is signed, so no
team id, certificate or profile is needed. Two places keep it:

- **Pull requests and `main`:** the `ios-package` job in `ci.yml` runs whenever the
  iOS leg runs, on its own runner beside `apple`, and keeps
  `inkuno-ios-unsigned.ipa` as the artifact `Inkuno-ios-unsigned` for 14 days.
- **Releases:** `release-native.yml` builds it beside the desktop binaries and,
  once the desktop release is published, attaches `inkuno-ios-unsigned.ipa` and
  its `.sha256` to the release. A failed iPhone build never holds back or
  changes the desktop release.

To install it, open the IPA in Sideloadly, AltStore or SideStore, which signs it
with your Apple ID on the way to the iPhone. A free Apple ID gives a 7-day
signature, the same limits as the paths below. To build the same file on a Mac:
`scripts/package-ios-ipa.sh dist`.

### Free sideload via AltStore / SideStore (community workaround, not smooth)

A free Personal Team can still install a development-signed (`debugging`)
IPA without a USB cable, using AltStore or SideStore. This is a community
workaround, not a smooth install: expect Apple-ID sign-in, weekly refreshes,
and free-account limits.

Prerequisites: the AltServer/SideServer helper reachable for refresh —
same Wi-Fi (AltStore) or VPN-connected SideServer (SideStore), an Apple ID
for (re)signing, and room under the free limits (3 App IDs, 10 apps per
7 days). The app still expires after 7 days and must be refreshed before it
stops launching.

Do not change the bundle id com.inkuno.Inkuno; renaming burns a free App ID
slot (3-app limit).

1. On the Mac, archive and export a development-signed IPA with the existing
   debugging options (`ios/ExportOptions-development.plist`, automatic
   signing, team from `ios/Local.xcconfig`):

   ```sh
   scripts/build-ios-core.sh release --device-only
   (cd ios && xcodegen generate)
   xcodebuild archive -project ios/Inkuno.xcodeproj -scheme Inkuno \
     -configuration Release -destination 'generic/platform=iOS' \
     -archivePath ios/build/Inkuno.xcarchive \
     -allowProvisioningUpdates DEVELOPMENT_TEAM="$(sed -n 's/^[[:space:]]*DEVELOPMENT_TEAM[[:space:]]*=[[:space:]]*\([A-Za-z0-9]*\).*/\1/p' ios/Local.xcconfig | tail -1)"
   xcodebuild -exportArchive -archivePath ios/build/Inkuno.xcarchive \
     -exportPath ios/build/export \
     -exportOptionsPlist ios/ExportOptions-development.plist
   ```

2. Send the resulting `ios/build/export/*.ipa` to the iPhone (AirDrop,
   Files, or the AltStore "My Apps" + install flow) and install it through
   AltStore / SideStore with the same Apple ID used for signing.
3. Refresh before the 7-day expiry (AltStore refreshes over Wi-Fi when the
   phone and the server share a network; SideStore refreshes via its
   VPN-connected SideServer). If the app stops launching, refresh
   or re-export and reinstall.

### CI

- **Apple** (the `apple` job in `ci.yml`, one `macos-26` runner) runs its iOS leg on
  pull requests and on pushes to `main` that touch the iOS app, the Rust FFI and
  logic crates, or the core build script. That leg runs `cargo test -p inkuno-ffi`,
  builds the simulator app without signing and runs the unit tests on the newest
  iPhone simulator. A failed run uploads `ios-test-results` (the `.xcresult`
  bundle). Labels `macos`, `ios` and `skip-macos` steer it: see CONTRIBUTING.md.
- **iOS package** (the `ios-package` job in `ci.yml`, its own `macos-26` runner)
  runs whenever the iOS leg runs and keeps the unsigned device IPA as the
  artifact `Inkuno-ios-unsigned` (see "Unsigned IPA from CI" above).
- **iOS release** (`release-ios.yml`) is paid-only (needs the Distribution
  certificate and ad-hoc profile below — not available on the free team). It
  runs on every tagged release as the `ios` job of `release-native.yml`, in
  parallel with the desktop builds. It makes an ad-hoc IPA (`release-testing`
  export) and uploads it as the workflow artifact `inkuno-ios-ipa`, kept thirty
  days. It waits for approval in the `ios-device` environment before it signs.
  It can still be run by hand with `gh workflow run release-ios.yml --ref main
  -f tag=vX.Y.Z`. The tag must match `crates/inkuno/Cargo.toml`. An ad-hoc IPA
  installs only on the devices listed in its profile. Without the `IOS_*`
  secrets and `APPLE_TEAM_ID`, a release skips the iOS build with a warning
  (the `signing` job, on Linux) and stays green; a by-hand run fails instead.
- **Release leg and gating.** The desktop publish does not need iOS, so an iOS
  failure or an unapproved build cannot block or cancel the desktop release. If
  iOS fails, the desktop release is still published. The signed IPA is never
  attached to the release (see below); the unsigned one is, after publish. `ios/project.yml`'s `MARKETING_VERSION` is
  bumped with the crate version in the release commit.

### Secrets for the iOS release

> Paid Apple Developer only. A free Personal Team has no Distribution
> certificate, so this section waits for a future contributor who owns
> Apple Developer.

Add these in **Settings → Environments → `ios-device`** (optionally with a
required reviewer), except the team id, which is a repository variable:

| Name | Type | Value |
| --- | --- | --- |
| `IOS_CERT_P12_BASE64` | environment secret | base64 of the exported certificate `.p12` |
| `IOS_CERT_PASSWORD` | environment secret | the password set on that `.p12` (must not be empty) |
| `IOS_PROFILE_BASE64` | environment secret | base64 of the ad-hoc `.mobileprovision` |
| `APPLE_TEAM_ID` | repository variable | your 10-character Apple team id |

To create them:

1. **Certificate.** In Xcode, open Settings → Accounts → Manage Certificates
   and add an **Apple Distribution** certificate. Ad-hoc IPAs are signed with
   a distribution certificate.
2. **Export it.** In Keychain Access, under My Certificates, select the
   `Apple Distribution: …` certificate (its private key must come along), then
   File → Export and save a `.p12` with a password.
3. **Register the device.** Find the iPhone UDID in Xcode under Window →
   Devices and Simulators (or from `xcrun devicectl list devices`). Add it at
   developer.apple.com → Certificates, Identifiers & Profiles → Devices.
4. **Profile.** Under Profiles, create an **Ad Hoc** profile for the App ID
   `com.inkuno.Inkuno` with that distribution certificate and the device, then
   download the `.mobileprovision`. Create it again after any device change.
5. **Set the secrets** (macOS):

   ```bash
   gh secret set IOS_CERT_P12_BASE64 --env ios-device < <(base64 -i dist.p12)
   gh secret set IOS_CERT_PASSWORD --env ios-device      # paste the password
   gh secret set IOS_PROFILE_BASE64 --env ios-device < <(base64 -i InkunoAdHoc.mobileprovision)
   gh variable set APPLE_TEAM_ID --body ABCDE12345
   ```

The certificate and the profile expire after a year. Renew them and update the
secrets. The workflow imports the `.p12` into a temporary keychain and deletes
that keychain at the end of the run. Nothing is committed.

See also [SIGNING-TRUTH](design/signing.md) for the overarching signing facts
and [AGENT-INSTALL](user/src/agent-install.md) for copy-paste install blocks.

### Kept out of the GitHub release

`scripts/publish-release.py` accepts only the macOS DMG and the Linux archive,
and it still does. The IPA stays the workflow artifact `inkuno-ios-ipa`. Do not
attach it to a release: it is ad-hoc signed and embeds its provisioning
profile, which lists the device UDIDs and the team ID, and the repo is public.

The unsigned IPA is different: it holds no profile, no team ID and no device
list. The `ios-unsigned-attach` job uploads it to the release after
`publish-release.py` has published the desktop set, so the publish check and
`SHA256SUMS` still cover exactly the desktop files.

See also [SIGNING-TRUTH](design/signing.md) for the overarching signing facts
and [AGENT-INSTALL](user/src/agent-install.md) for copy-paste install blocks.
