<img src="assets/icon.svg" alt="ZariNotes icon" width="88">

# ZariNotes

ZariNotes is an offline Markdown notes app. Pick any folder on your computer and start writing. Your notes stay right there as plain `.md` files.

<p>
  <img src="docs/screenshot-dark.png" alt="ZariNotes in Dark (Ink) theme" width="49%">
  <img src="docs/screenshot-light.png" alt="ZariNotes in Light (Paper) theme" width="49%">
</p>

## What it does

- Keeps your notes as ordinary `.md` files in any local folder.
- Lets you write in Live preview (click a line to edit its Markdown) or switch to raw Source mode whenever you like.
- Links notes together with `[[Note]]` wikilinks or standard Markdown links, with a backlinks panel underneath.
- Saves pasted clipboard images into a `.images` folder beside the note, and lets you drag their corner to resize them.
- Filters notes in the sidebar and searches inside the open note with **Ctrl+F**.
- Comes with Light (Paper) and Dark (Ink) themes, plus custom colors and fonts in Settings.

## Install

### Debian & Fedora (x86-64)

Download the latest package from [GitHub Releases](https://github.com/ZariTen/ZariNotes/releases). Open it with your software installer, or run the command below from your Downloads folder (replace the filename with the one you downloaded):

```sh
# Debian 13
sudo apt install ./zarinotes_0.1.0-1_amd64.deb

# Fedora 45
sudo dnf install ./zarinotes-0.1.0-1.fc45.x86_64.rpm
```

To update later, just install the newer package the same way. Releases include `SHA256SUMS` if you want to check your download.

<details>
<summary>Bazzite / Fedora Atomic</summary>

Install the `.rpm` with `dnf` **inside a Fedora Distrobox**, then export it to your app menu from inside the box:

```sh
distrobox-export --app zarinotes
```

</details>

### Nix

Try it without installing:

```sh
nix run github:ZariTen/ZariNotes
```

Or install it to your profile (log out and back in if it does not show up in your app launcher right away):

```sh
nix profile install github:ZariTen/ZariNotes
```

<details>
<summary>NixOS / Home Manager flake setup</summary>

```nix
{
  inputs.zarinotes.url = "github:ZariTen/ZariNotes";

  # NixOS
  environment.systemPackages = [
    inputs.zarinotes.packages.x86_64-linux.default
  ];

  # Home Manager
  # home.packages = [
  #   inputs.zarinotes.packages.${pkgs.stdenv.hostPlatform.system}.default
  # ];
}
```

</details>

### Build from source

You need Rust 1.88+ (edition 2024), or you can enter the dev shell with `nix develop`:

```sh
# Run without installing
cargo run --release

# Or build and install for your user under ~/.local (no root)
./install.sh
```

Make sure `~/.local/bin` is on your `PATH`. Log out and back in if ZariNotes does not appear in your launcher right away.

## Quick start

1. Click **Open folder** and pick a folder of Markdown notes.
2. Click **New note** or right-click in the sidebar to add notes and folders, or delete them.
3. Click any line in a note to edit it.

| Shortcut | Action |
| --- | --- |
| **Ctrl+S** | Save note |
| **Ctrl+E** | Switch between Live and Source mode |
| **Ctrl+F** | Find in note (**Enter** for next match, **Esc** to close) |
| **Ctrl+V** | Paste text or save a clipboard image into the note |
| **Ctrl+Z** / **Ctrl+Shift+Z** | Undo / Redo |

*(Use **Cmd** instead of **Ctrl** on macOS.)*

## License

ZariNotes is free software written in Rust with [GPUI](https://gpui.rs), licensed under [GPL-3.0-or-later](LICENSE).
