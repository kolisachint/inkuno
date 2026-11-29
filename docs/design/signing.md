# Signing & distribution truth

Honest current facts about how Inkuno ships on Apple platforms, why it is
this way, and what a paid Apple Developer account would unlock. This doc is
the overarching truth; the install walkthroughs live in
`../user/src/install.md` (macOS) and `../releasing.md` §iOS (iPhone).

## Current facts

### macOS DMG: ad-hoc signed, not notarized

- The DMG (`inkuno-macos.dmg`, built by `../../scripts/bundle-macos.sh`) wraps
  `Inkuno.app` signed **ad hoc** (`codesign --force --sign -`). There is no
  Developer ID signature and no notarization.
- Because the app is downloaded from the internet, macOS attaches the
  quarantine flag, and Gatekeeper blocks the first launch ("Apple could not
  verify…", "damaged", or similar — wording varies by macOS version,
  including Sequoia).
- First launch needs the human owner to approve it once, in
  **System Settings → Privacy & Security → Open Anyway**, then click
  **Open** in the confirmation dialog.
- Terminal fallback (same effect, owner runs it):
  `xattr -dr com.apple.quarantine /Applications/Inkuno.app`, then open
  the app again.
- No admin password is needed for the Open Anyway click itself; moving the
  app into `/Applications` may ask for one.

### iOS: owner-only dev build, no public link

- The native wrapper (`ios/`, bundle id **`com.inkuno.Inkuno`**, iOS 17+,
  iPhone only) installs **only on the owner's own iPhone**, built from the
  owner's Mac with `../../scripts/ios-device.sh`.
- The owner's team is a **free Personal Team**, so device builds **expire
  after 7 days** and must be rebuilt/reinstalled weekly.
- There is **no TestFlight link, no App Store listing, and no public IPA
  download**. Do not promise or invent one.
- `release-ios.yml` produces an ad-hoc IPA (`release-testing` export) as a 30-day workflow artifact only (`retention-days: 30` on `inkuno-ios-ipa`; the 7-day expiry is the app signature's, not the artifact's); it never attaches to a GitHub release (`scripts/publish-release.py` accepts macOS + Linux assets and nothing else). An ad-hoc profile installs only on the devices listed in it, and creating one needs a paid certificate.

### Locked constants

- Bundle id **`com.inkuno.Inkuno`** is locked: the Xcode project, the
  ad-hoc profile check in `release-ios.yml`, and the launch step in
  `scripts/ios-device.sh` all assume it. Do not rename it without the owner.
- **No auto-update.** Per `../user/src/updates.md`, Inkuno never checks
  for, downloads, or installs updates. Every upgrade is manual
  (`../user/src/install.md` §Upgrading).

## Why it is this way

- Solo developer, **no paid ($99/yr) Apple Developer membership**.
- macOS: Developer ID signing + notarization (`notarytool`, `stapler`)
  requires the paid membership, so the DMG stays ad hoc until then.
- iOS: TestFlight / App Store / ad-hoc distribution all require the paid
  membership, so installs stay owner-dev-builds until then.
- Waiting for a contributor who **owns a paid Apple Developer membership
  and collaborates** (enrolls the App ID, provides signing, works with the
  owner on releases) — not a drive-by secret drop.

## Future needs (once there is a paid team)

- **Team owner:** the contributor's personal team or an organization team —
  owner's choice, decided together before anything is registered.
- **macOS DMG:** Developer ID Application certificate → sign the `.app`,
  `notarytool submit` + `stapler staple` the DMG, verify with
  `spctl -a -vv` / `codesign -dv --verbose=4`.
- **iOS:** App Store Connect record for `com.inkuno.Inkuno` → TestFlight
  internal → external → 1.0 listing. Register the bundle id under the paid
  team first; recreate profiles after any device change.
- **Secrets / variables to set then** (names already used by the pipeline):
  `MACOS_CERT_P12` (+ password), `NOTARY_*` (Apple ID / app-specific
  password / team id for `notarytool`), `IOS_CERT_P12_BASE64`,
  `IOS_CERT_PASSWORD`, `IOS_PROFILE_BASE64`, and the repository variable
  `APPLE_TEAM_ID` (see `releasing.md` §Secrets for the iOS release for the full table). Certificates and profiles expire yearly — renew and
  rotate the secrets.
- Until all of that exists, the Current facts above stay true.

## What agents can / cannot do

**Can (with the owner's Mac in front of them):**

- Give copy-paste Mac install + verify commands (download DMG, attach,
  copy to `/Applications`, `xattr` fallback, `open`, `spctl`/`codesign`
  checks) — see `../user/src/agent-install.md`.
- Walk through the iOS dev-build prerequisites and `../../scripts/ios-device.sh`.
- Explain AltStore / SideStore sideloading as an owner-operated workaround
  (still 7-day refresh on a free team).

**Cannot:**

- Click **Open Anyway** for the user, or approve any Gatekeeper dialog.
- Supply the user's admin password, or run `sudo` without asking first.
- Bypass MDM / enterprise policy that blocks unsigned apps.
- Push a build to anyone's iPhone remotely, or reach any iPhone that is
  not USB-connected to the Mac running the command.
- Create, conjure, or link a TestFlight / App Store page — none exists.
- Share, export, or invent signing certificates or provisioning profiles.
