# activated

Activate daemon for Wayland compositors. And macOS too I guess

![The "Activate Windows" watermark on a KDE Plasma desktop](assets/screenshot.png)

`activated` draws the "Activate Windows" watermark in the bottom right corner of your screen above every window as accurately as possible. The measurements (font size, positioning, colors, etc.) come straight from `CImmersiveWatermark` inside of explorer.exe (as of Windows 11 24H2, build 26100.10068).

## Requirements

| Requirement | Description                                            |
| ----------- | ------------------------------------------------------ |
| Compositor  | Wayland with `zwlr_layer_shell_v1` and `wp_viewporter` |
| Font        | Segoe UI for the Windows look, not included            |

- Works on KWin, Sway, Hyprland, niri and COSMIC. No GNOME because I don't want to write & maintain a shell extension 😍😍🥰🥰🫰🫰
- BYO Segoe UI, for obvious reasons. Ships with Windows at `C:\Windows\Fonts\segoeui.ttf`. Install it as a font or pass the file with `--font`.
  - _wink wink, nudge nudge:_ <https://aka.ms/segoeuifont>
  - Otherwise, the system sans-serif font is used.

## Usage

```sh
activated --font /path/to/segoeui.ttf
```

```sh
activated --title "Activate Linux" --body "Go to Settings to activate Linux."
```

| Option                   | Description                                                                                                                                         |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `--title <TEXT>`         | First line. Default: `Activate Windows`                                                                                                             |
| `--body <TEXT>`          | Second line. Default: `Go to Settings to activate Windows.`                                                                                         |
| `--font <PATH>`          | Font file. Default: the Segoe UI family from fontconfig (or the fallback system sans-serif)                                                         |
| `--font-index <N>`       | Which font to use from a file that holds several, such as a `.ttc`. Default: `0`                                                                    |
| `--output <NAMES>`       | Outputs to display on, such as `DP-1,HDMI-A-1`, or `all`                                                                                            |
| `--high-contrast <MODE>` | Fully opaque, as in Windows high contrast mode: `off`, `on` or `auto`. Default: `auto`, which follows the system's contrast setting, where possible |

> [!NOTE]
> `--output` defaults to the primary display on KDE, COSMIC, and Hyprland (set by `cursor:default_monitor`). Other compositors such as Sway and niri default to the first enumerated display. You should set this flag on said compositors.

## Installation

### Release binaries

Each [release](https://github.com/tetra-fox/activated/releases) has a binary for Linux and macOS, on amd64 and arm64. The Linux ones need glibc 2.35 or newer and fontconfig.

```sh
chmod +x activated-linux-amd64
./activated-linux-amd64
```

The macOS binaries aren't notarized, so one downloaded with a browser needs its quarantine flag removed first:

```sh
xattr -d com.apple.quarantine activated-macos-universal
```

### Nix

```sh
nix run github:tetra-fox/activated -- --font /path/to/segoeui.ttf
```

Every push to `main` and every release is built and pushed to [tetra-fox.cachix.org](https://tetra-fox.cachix.org). Add it as a substituter to download `activated` instead of building it:

```nix
nix.settings = {
  substituters = ["https://tetra-fox.cachix.org"];
  trusted-public-keys = ["tetra-fox.cachix.org-1:l70MnHbfeZm2unwKH47I42/imLanZMMSxJbqoS0FvEs="];
};
```

### Home Manager

The module runs `activated` as a user service: a systemd unit on Linux, a launchd agent on macOS.

```nix
{
  inputs.activated.url = "github:tetra-fox/activated";

  # in the Home Manager configuration
  imports = [inputs.activated.homeManagerModules.default];

  services.activated = {
    enable = true;
    font = "/path/to/segoeui.ttf";
    # psst, my nurpkgs repo has a derivation (tetra-fox/nurpkgs)
    # this way, you're able to keep the font in the nix store:
    # font = "${pkgs.segoe-ui}/share/fonts/truetype/Segoe UI.ttf";
  };
}
```

| Option         | Description                 |
| -------------- | --------------------------- |
| `enable`       | Run the service             |
| `package`      | Package to run              |
| `title`        | First line                  |
| `body`         | Second line                 |
| `font`         | Font file                   |
| `fontIndex`    | Font number inside a `.ttc` |
| `output`       | Output names                |
| `highContrast` | `"off"`, `"on"` or `"auto"` |

### Cargo

Building needs pkg-config, FreeType and fontconfig.

```sh
cargo install --git https://github.com/tetra-fox/activated
```

## Limitations

- English by default. Windows picks its text and font by display language (see [STRINGS.md](/STRINGS.md))
- On Linux, a panel at the top or left shifts the watermark by 5% of the panel's thickness (a pixel or two) compared to Windows, because Wayland doesn't say where the usable area starts. Sorry it's not 1000000% pixel perfect accurate.
- Text is rasterized by FreeType. GDI ClearType hints and weights glyphs slightly differently. You probably won't notice this and I don't really want to RE ClearType.

## License

GPL-3.0-or-later

The release binaries include FreeType. Portions of this software are copyright © The FreeType Project (<https://freetype.org>). All rights reserved.
