# Agent-assisted install

Copy-paste blocks an agent can hand to the Inkuno owner for macOS and iOS
installs. Read [signing & distribution truth](https://github.com/kolisachint/inkuno/blob/main/docs/design/signing.md) first for what is and is not possible:
no remote pushes, no TestFlight link, the human approves Gatekeeper.

## Safety rules

- **Ask before `sudo`.** Never run `sudo` / admin-password commands without
  the owner's explicit go-ahead, each time.
- **Never share certs.** Do not ask for, accept, paste, or transmit
  `.p12` files, passwords, provisioning profiles, or API keys in chat.
- **Confirm the bundle id.** iOS work assumes `com.inkuno.Inkuno`. If
  anything shows a different bundle id, stop and ask the owner.
- The owner performs every GUI approval (Open Anyway, Trust, launch taps).
  The agent prepares commands; the human clicks.

## Mac agent block (copy-paste)

Hand this to the owner on their Mac (macOS 11+, Apple Silicon or Intel):

```bash
# 1. Download the latest DMG.
curl -LO https://github.com/kolisachint/inkuno/releases/latest/download/inkuno-macos.dmg

# 2. Attach it and copy Inkuno to Applications (Finder also works:
#    open the DMG and drag Inkuno onto Applications).
hdiutil attach inkuno-macos.dmg
cp -R "/Volumes/Inkuno/Inkuno.app" /Applications/
hdiutil detach "/Volumes/Inkuno"

# 3. First launch: open it once so Gatekeeper shows the block…
open /Applications/Inkuno.app
```

When macOS blocks the first launch ("Apple could not verify…", "damaged",
or similar — exact wording varies, including on Sequoia), the **owner**
approves it:

1. Open **System Settings → Privacy & Security**.
2. Scroll down to the Inkuno notice and click **Open Anyway**.
3. Click **Open** in the confirmation dialog.

Fallback when the button is missing (owner runs it, no `sudo` needed):

```bash
xattr -dr com.apple.quarantine /Applications/Inkuno.app
open /Applications/Inkuno.app
```

Verify the install:

```bash
spctl -a -vv /Applications/Inkuno.app || true        # expect ad-hoc rejection wording, not a pass
codesign -dv --verbose=4 /Applications/Inkuno.app    # expect Authority=(not bound) / ad-hoc
/Applications/Inkuno.app/Contents/MacOS/inkuno --version
```

Notes for the agent:

- Copying into `/Applications` may prompt for an **admin password** — the
  owner types it; never ask them to paste it to you.
- TCC prompts (files, camera, accessibility) belong to the owner; do not
  promise to pre-approve them.
- Upgrades are manual (no auto-update): download the new DMG and drop it
  on Applications again.

## iOS agent block (copy-paste)

There is **no remote push and no TestFlight**. The owner builds on their Mac
for their own USB-connected iPhone.

Prerequisites (owner's Mac):

- macOS with full Xcode from the App Store (`/Applications/Xcode.app`),
  iPhone paired, unlocked, tapped **Trust**.
- `brew install xcodegen`.
- `ios/Local.xcconfig` (gitignored) containing the owner's team id:

```
DEVELOPMENT_TEAM = ABCDE12345
```

Build + install + launch (from the repo root):

```bash
scripts/ios-device.sh                          # debug build (default)
scripts/ios-device.sh release                  # release build
IOS_DEVICE_ID=<udid> scripts/ios-device.sh     # only with several iPhones connected
```

List device ids with `xcrun devicectl list devices`. The script builds the
Rust core, generates the Xcode project with xcodegen, builds for the device
into `ios/build`, installs with `xcrun devicectl`, and launches
`com.inkuno.Inkuno`. It stops with a clear message when the xcconfig is
missing or no iPhone is connected.

Owner-operated workaround: **AltStore / SideStore** sideloading works with
the owner's Apple ID, but on a free Personal Team the app still **expires
after 7 days** and needs a refresh from the Mac (Wi-Fi refresh included).
Limits: one PC-paired AltStore per Apple ID, a small sideloaded-app cap,
and no TestFlight-style public link.

Do **not** promise: TestFlight invites, App Store search results, a
downloadable IPA link, or installs on any iPhone not plugged into this Mac.
