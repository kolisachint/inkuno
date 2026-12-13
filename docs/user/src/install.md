# Install

| Your system | How |
|---|---|
| Linux, x86_64 | [Ready-made binary](#linux) |
| Linux, aarch64 | [Ready-made binary](#linux) |
| macOS 11 or later | [Disk image](#macos) |
| Ubuntu, Linux Mint, Debian | [Build from source](#ubuntu-linux-mint-debian) |
| Fedora | [Build from source](#fedora) |
| Another Linux distribution | [Build from source](#other-linux-distributions) |

macOS and Linux have a ready-made download. Everywhere else, Inkuno is compiled on your machine. The first build takes a few minutes.

Compiling needs a recent stable Rust. If `rustc --version` shows less than 1.100, install Rust with [rustup](https://rustup.rs).

## Linux

Every release ships a ready-made `inkuno` binary for x86_64 and aarch64 (Raspberry Pi, Apple Silicon Linux, ARM servers). Unpack it somewhere on your `PATH`:

```bash
# x86_64
curl -LO https://github.com/kolisachint/inkuno/releases/latest/download/inkuno-linux-x86_64.tar.gz
tar -xzf inkuno-linux-x86_64.tar.gz
sudo install inkuno /usr/local/bin/
```

```bash
# aarch64
curl -LO https://github.com/kolisachint/inkuno/releases/latest/download/inkuno-linux-aarch64.tar.gz
tar -xzf inkuno-linux-aarch64.tar.gz
sudo install inkuno /usr/local/bin/
```

The binary needs the WebKitGTK 4.1 libraries, which the HTML viewer (`inkuno view`) uses. Install them first, or the program does not start: `libwebkit2gtk-4.1-0` on Debian and Ubuntu, `webkit2gtk4.1` on Fedora.

## macOS

> **Free build: not notarized.** Notarization needs a paid Apple Developer
> account, which this solo project doesn't have, so the app is signed ad hoc
> only. That means macOS blocks the first launch — it takes a few extra
> clicks, not just a double-click. A smooth double-click comes when a team
> contributor owns signing — see [Releasing](https://github.com/kolisachint/inkuno/blob/main/docs/releasing.md).
>
> Universal binary: runs on Apple Silicon and Intel, macOS 11 or later
> (including Sequoia).

On macOS 26 and later, Inkuno has a dark icon as well as the light one, and works with the clear and tinted looks. Pick the look in **System Settings > Appearance > Icon & widget style**: **Dark** with **Auto** follows light and dark mode, **Default** keeps the light icon. macOS 15 and earlier show the light icon in every mode.

The app opens `.md` and `.markdown` files, and carries the user guide inside itself under `Inkuno.app/Contents/Resources/Guide/` (the same pages `inkuno guide` prints). A fresh vault seeds the same pages as `Welcome.md` plus a `Guide/` folder.

1. Download [`inkuno-macos.dmg`](https://github.com/kolisachint/inkuno/releases/latest/download/inkuno-macos.dmg) and open it.
2. Drag **Inkuno** to **Applications**.
3. In Finder, open **Applications** and double-click **Inkuno**. macOS blocks it (it was not notarized, so Apple cannot check it for malicious software).
4. Open **System Settings > Privacy & Security**, scroll to the Inkuno message, and click **Open Anyway** (you may need an administrator password), then **Open** in the confirmation dialog.

If the button is missing, wait a minute and try launching Inkuno once more —
macOS only shows it after a blocked launch.

*Fallback:* instead of step 4, run this once in a terminal:

```bash
xattr -dr com.apple.quarantine /Applications/Inkuno.app
```

**To compile it yourself**, you need Xcode (the full app, for the Metal shader compiler) and Rust:

```bash
git clone https://github.com/kolisachint/inkuno.git
cd inkuno
cargo install --path crates/inkuno --locked
```

This installs the `inkuno` command in `~/.cargo/bin`, without the `.app` bundle. Start it from a terminal.

Why this is needed: [signing & distribution truth](https://github.com/kolisachint/inkuno/blob/main/docs/design/signing.md); agent-assisted install steps: [agent-assisted install](agent-install.md).

## Ubuntu, Linux Mint, Debian

1. Install the build tools and libraries:

   ```bash
   sudo apt install build-essential pkg-config libfontconfig-dev libfreetype-dev \
     libwayland-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libvulkan1 \
     libwebkit2gtk-4.1-dev \
     fonts-noto-color-emoji
   ```

2. Install Rust with [rustup](https://rustup.rs). The `cargo` from apt is usually too old.

3. Build and install:

   ```bash
   git clone https://github.com/kolisachint/inkuno.git
   cd inkuno
   make
   sudo make install
   ```

## Fedora

Follow the [steps above](#ubuntu-linux-mint-debian) with these packages. Their names have not been tested.

```bash
sudo dnf install gcc pkgconf-pkg-config fontconfig-devel freetype-devel \
  wayland-devel libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel vulkan-loader \
  webkit2gtk4.1-devel google-noto-color-emoji-fonts
```

## Other Linux distributions

You need:

- the development files of fontconfig, freetype, Wayland, libxcb and libxkbcommon (with its X11 part);
- the development files of WebKitGTK 4.1 (`libwebkit2gtk-4.1-dev`, or `webkit2gtk4.1-devel` on Fedora), for the HTML viewer;
- a Vulkan driver for your GPU;
- an emoji font, such as Noto Color Emoji, for 🎉 in notes and names;
- Rust.

Then:

```bash
make                    # cargo build --release --locked
sudo make install       # PREFIX=/usr/local by default, PREFIX=/usr for a system-wide install
```

`make install` adds the `inkuno` command, an entry in your application menu, and its icon. `sudo make uninstall` removes them.

## Upgrading

Inkuno [never checks for updates](updates.md): fetch the new release yourself, the same way you installed the app.

| Installed with | Upgrade |
|---|---|
| Linux, ready-made binary | download the new archive and put the binary on your `PATH` again |
| macOS, `.dmg` | download the new `.dmg` and drop Inkuno on Applications again |
| `make install` | `git pull`, then `make` and `sudo make install` |
| `cargo install` | `git pull`, then `cargo install --path crates/inkuno --locked` |

## Coming from encre

Inkuno was called *encre* until version 0.1.4. Your notes are untouched. Settings saved under the old name are still read, and written under the new one the next time they change.

| Installed encre with | Before upgrading |
|---|---|
| `make install` | `sudo make uninstall` in the old checkout, before `git pull` |
| `cargo install` | `cargo uninstall encre` |
