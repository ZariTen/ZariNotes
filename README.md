# ZariNotes

<img src="assets/icon.svg" alt="" width="88">

ZariNotes is an offline Markdown writer. It is free software, written in Rust with [iced](https://iced.rs). Notes stay in a folder on your computer. The license is GPL-3.0-or-later.

## Install

Download the package for x86-64 from [GitHub Releases](https://github.com/ZariTen/ZariNotes/releases). From the download folder, open it with your software installer or run the matching command below. Replace the filename with the one you downloaded.

```sh
# Debian 13
sudo apt install ./zarinotes_0.1.0-1_amd64.deb

# Fedora 45
sudo dnf install ./zarinotes-0.1.0-1.fc45.x86_64.rpm
```

On Bazzite or another Fedora Atomic desktop, install the RPM with `dnf` **inside a Fedora Distrobox**, then run `distrobox-export --app zarinotes` from inside the box to add it to your app menu.

To update, install the newer package the same way. Releases include `SHA256SUMS` if you want to verify your download.

Alternatively, `./install.sh` builds the release binary and installs it, the desktop entry, and the icon under `~/.local` (no root). `~/.local/bin` must be on `PATH`. Log out and back in if the launcher does not show the new entry.

Nix installs that same desktop entry. Add the flake as an input:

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

Or, without a configuration: `nix profile install github:ZariTen/ZariNotes`. Log out and back in if the launcher does not pick up the new entry. `nix run github:ZariTen/ZariNotes` starts it without installing.

## Find in a note

Press **Ctrl+F** (**Cmd+F** on macOS) to find text in the open note in either Live or Source mode. Search ignores case. Press **Enter** for the next match, use **Previous** to go back, or press **Esc** to close Find.

## Build & run

On NixOS / with Nix flakes:

```sh
nix develop
cargo run --release
```

Elsewhere: install a Rust toolchain (edition 2024, 1.88+) and run `cargo run --release`.
