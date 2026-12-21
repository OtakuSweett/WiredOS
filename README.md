<p align="center">
  <h1>WiredOS</h1>
  A native <b>Rust</b> desktop shell fork of <a href="https://github.com/Axenide/Ambxst">Ambxst</a> for Wayland/Hyprland.
</p>

  <p align="center">
  <a href="https://github.com/Axenide/Ambxst">
    <img src="https://img.shields.io/badge/Upstream-Ambxst-blue?style=for-the-badge&logo=github&logoColor=D9E0EE&labelColor=000000" alt="Upstream Ambxst">
  </a>
  <a href="./LICENSE">
    <img src="https://img.shields.io/badge/License-AGPL--3.0-green?style=for-the-badge&labelColor=000000" alt="AGPL-3.0 License">
  </a>
</p>

**WiredOS** is a native Rust fork/rewrite of [Ambxst](https://github.com/Axenide/Ambxst). It keeps the desktop shell experience while cutting per-process memory and idle CPU, replacing external CLI tool chains with in-process Rust crates, and improving runtime stability under load.

---

## Per-Process Comparison (WiredOS vs. Upstream Ambxst)

### Table A — Core Idle Summary (2 s Window)

| Metric | WiredOS Core | Ambxst Core | Difference |
| --- | ---: | ---: | --- |
| **PSS** | **138.80 MiB** | 418.21 MiB | **3.01× lower (-66.8%)** |
| **RSS** | **198.69 MiB** | 508.96 MiB | **2.56× lower (-61.0%)** |
| **Threads** | **67** | 70 | **-3** |
| **Idle CPU (2 s)** | **0.00%** | 3.96% | `qs` active idle work |

*`SwapPss` was `0.00 MiB` for all measured processes; two `/proc/<pid>/stat` samples ~2 s apart at idle. Optional `wiredos-dm` runs as root so its memory was not readable unprivileged (1 thread, 0.00% idle CPU); Ambxst's `hypridle` auxiliary process used `1.30 MiB` PSS / `7.21 MiB` RSS (2 threads, 0.00% idle CPU) and is excluded from the core subtotal.*

### Table B — Per-Process Breakdown

**WiredOS (Rust, GTK4 + Cairo):**

| Process | Role | PSS | RSS | Threads | Idle CPU |
| --- | --- | ---: | ---: | ---: | ---: |
| `wiredos-shell` | GTK4 + `gtk4-layer-shell` UI shell (`src/main.rs`) | 125.47 MiB | 171.70 MiB | 41 | 0.00% |
| `wiredos-daemon` | Native IPC daemon (`src/daemon_main.rs`) | 11.57 MiB | 21.09 MiB | 24 | 0.00% |
| `wiredos-wallpaper` | Pure `wl_shm` + `zwlr_layer_shell_v1` wallpaper daemon | 1.20 MiB | 3.36 MiB | 1 | 0.00% |
| `wiredos-boot` | Native session supervisor (`src/boot_main/main.rs`) | 0.56 MiB | 2.55 MiB | 1 | 0.00% |

**Ambxst (Quickshell/QML + Go):**

| Process | Role | PSS | RSS | Threads | Idle CPU |
| --- | --- | ---: | ---: | ---: | ---: |
| `qs` (Quickshell) | C++/Qt/QML runtime rendering `shell.qml` (234 QML files) | 366.23 MiB | 456.95 MiB | 34 | 3.96% |
| `ambxst` | Statically linked Go launcher/CLI | 30.86 MiB | 30.88 MiB | 19 | 0.00% |
| `axctl` | Statically linked Go backend control daemon | 21.12 MiB | 21.13 MiB | 17 | 0.00% |

---

## Feature & Dependency Comparison (Codebase Audit)

Static inspection of upstream Ambxst QML (`234` `.qml` files) found `137` `Process {` blocks and `112` `Timer {` blocks delegating core tasks to external CLIs (`playerctl`: 31, `nmcli`: 27, `tesseract`: 21, `wpctl`: 19, `brightnessctl`: 15, `bluetoothctl`: 14, `wl-paste`: 7, `ffmpeg`: 6, `zbarimg`: 1, `wl-copy`: 1, `slurp`: 1, `grim`: 1).

| Feature | Ambxst (upstream) | WiredOS (native Rust) |
| --- | --- | --- |
| **Clipboard** | `wl-paste` / `wl-copy` + DB files | Native `wl-clipboard-rs` in `wiredos-daemon` (respects `x-kde-passwordManagerHint`) |
| **OCR** | `tesseract` CLI (21 refs) | Native `ort` (ONNX Runtime) + PaddleOCR `--lang auto` in ephemeral `wiredos-helper` (SHA256-verified models outside Git) |
| **QR / Barcodes** | `zbarimg` CLI (1 ref) | Native `zedbar` scanner; copies result and safely auto-opens only `http://`/`https://` URLs via `xdg-open` |
| **Screenshots** | `grim` + `slurp` CLIs | Native `libwayshot` + built-in region select, preview, and editor surfaces |
| **Screen Recording** | `ffmpeg` CLI (6 refs) | Native daemon recorder (`src/daemon/recorder.rs`) + helper media workers |
| **Media & Audio** | `playerctl` (31) / `wpctl` (19) | Native `zbus` (MPRIS, `async-io` backend) + `libpulse-binding` / `libpulse-simple-binding` |
| **Network / Bluetooth** | `nmcli` (27) / `bluetoothctl` (14) | Native `nmrs` + `zbus` BlueZ integration + local `firewalld` status card |
| **Theming & Palettes** | External palette generation | Native `material-colors` + `wiredos-style-ir` (optional `tiny-skia`) |
| **Wallpaper** | External / QML surface | Pure `wl_shm` + `zwlr_layer_shell_v1` (`wiredos-wallpaper`) |
| **Launcher** | QML shell process calls | Native `inotify` app indexing across XDG & Flatpak |
| **Display Manager** | External (`sddm`, etc.) | Optional `wiredos-dm` native PAM supervisor (zero GTK/GLib/Tokio; strictly opt-in) |
| **Vault Integration** | — | Generic optional `special:vault silent` window rule for KeePassXC |
| **Localization** | QML translations | `resources/translations/`: English (`en`), Spanish (`es`), Russian (`ru`) |

---

## WiredOS Binaries, Crates & Modules

- **Workspace binaries (`Cargo.toml`):** `wiredos-shell`, `wiredos-daemon`, `wiredos-boot`, `wiredos-install`, `wiredos-greeter`.
- **Workspace crates (`crates/`):**
  - `wiredos-dm` — native PAM display manager supervisor (`libc` only).
  - `wiredos-helper` — ephemeral worker for OCR (`ort`/`ndarray`), V4L2 cam, media, and network watchdog.
  - `wiredos-style-ir` — toolkit-agnostic style IR with optional `tiny-skia` adapter.
  - `wiredos-wallpaper` — pure `wl_shm` Wayland wallpaper daemon.
- **Shell surfaces (`src/surfaces/`):** `bar`, `dock`, `notch`, `launcher` (emoji & clipboard tabs), `notes_tab`, `notifications`, `overlays`/OSD, `overview`, `dashboard`, `capture` (mirror, region select, recorder, screenshot editor/preview), `network` (Wi-Fi & firewall), `bluetooth`, `presets`, `theme_edit`, `binds_panel`, `compositor_panel`, `shell_panel`, `system_panel`, `mods_panel`, `settings`/`settings_window`, `lockscreen`, `menus` (power menu, tools), `polkit_dialog`.
- **Daemon IPC endpoints (`src/daemon/ipc/`):** `audio`, `capture`, `clipboard`, `compositor`, `config`, `content`, `idle_sleep`, `misc`, `modes`, `mods`, `net_bt`, `secure`, `system_info`.

---

## Loading, Animations & Stability (Static Code Analysis)

*Fluency and responsiveness observations below are based on static code inspection rather than synthetic frametime benchmarks.*

- **Event-driven animation:** `AnimTrack` (`src/shell/animation.rs`) uses GLib monotonic timestamps synchronized with GTK/Wayland frame clocks so frames are scheduled only during active animations and scale to the monitor's native refresh rate. `Motion::load()` automatically drops animation duration to `0 ms` during Game Mode or AI Mode.
- **Zero-polling idle:** `zbus` is configured with `default-features = false, features = ["async-io", "blocking-api"]` to avoid spawning an extra multi-threaded Tokio worker pool per process. Combined with `GSK_RENDERER=cairo`, idle CPU measured `0.00%` across all `wiredos-*` processes.
- **Stability counts across `src/` + `crates/` (excluding `#[cfg(test)]`):**
  - Rust **Edition 2024** across all 5 `Cargo.toml` manifests.
  - `2` `.unwrap()` and `2` `.expect()` occurrences.
  - `256` `unsafe` occurrences (concentrated in FFI/Wayland/PAM/system bindings).
  - `934` `.downgrade()` weak-reference sites (preventing GTK/GLib reference cycles).
  - `48` `try_borrow_mut` guards (preventing `BorrowMutError` re-entrancy panics).
  - `64` `safe_remove_source` timer removals (preventing `glib::SourceId::remove` panics).
- **Security defaults:** clipboard skips `x-kde-passwordManagerHint` entries; QR/barcode auto-open permits only `http://` and `https://` URLs via `xdg-open`.

---

## Installation (Arch Linux / CachyOS)

### Requirements
- **Required:** `rust`, `gtk4`, `gtk4-layer-shell`, `cairo`, `wayland`, `libpipewire`, `dbus`, `xdg-utils`, `pkgconf`
- **Optional (`--with-optional`):** `noto-fonts-cjk`, `keepassxc`, `flatpak`

### Quick Start
```bash
git clone https://github.com/OtakuSweett/wiredos.git wiredos
cd wiredos
./install.sh --dry-run --yes --with-ocr-models=all
./install.sh --with-ocr-models=all
```

Running `./install.sh` interactively without `--yes` prompts you to choose which compositor config(s) to install. With `--yes`, it uses `--compositor=auto`.

### `install.sh` Options

| Flag | Description |
| --- | --- |
| `--dry-run` | Print actions without modifying the system |
| `--yes` | Skip interactive confirmation prompts |
| `--skip-deps` | Skip `pacman` dependency installation |
| `--with-optional` | Also install optional `pacman` packages (`noto-fonts-cjk`, `keepassxc`, `flatpak`) |
| `--skip-build` | Skip `cargo build --release --workspace` |
| `--skip-services` | Skip systemd user unit generation and enablement |
| `--enable-dm` | Print opt-in instructions for `wiredos-dm.service` (never auto-started) |
| `--with-ocr-models=MODE` | Verify/fetch OCR models: `none` \| `latin` \| `jp` \| `all` (default: `none`) |
| `--compositor=MODE` | Install drop-in config: `ask` \| `auto` \| `hyprland` \| `sway` \| `niri` \| `all` \| `none` |
| `--skip-compositor-config` | Alias for `--compositor=none` |
| `--prefix=DIR` | Install binaries into `DIR` (default: `$XDG_BIN_HOME` or `~/.local/bin`) |
| `--uninstall` | Disable/remove systemd user units, drop-ins, delimited blocks, and installed binaries |
| `--purge-data` | With `--uninstall`, also remove OCR models and data dir |
| `-h`, `--help` | Show help |

Environment variable: `WIREDOS_OCR_BASE_URL` (optional base URL hosting verified OCR model files).

### Non-Destructive Compositor Integration
`./install.sh` installs WiredOS as a drop-in (`wiredos.conf` / `wiredos.kdl`), creates a timestamped backup before adding an idempotent delimited `source`/`include` block, and never overwrites your personal dotfiles.

| Compositor | Template | Support |
| --- | --- | --- |
| **Hyprland (Lua, 0.57+)** | [examples/hyprland-wiredos.lua](examples/hyprland-wiredos.lua) | Full support (recommended, modern Lua API) |
| **Hyprland (legacy `.conf`)** | [examples/hyprland-wiredos.conf](examples/hyprland-wiredos.conf) | Full support |
| **Sway / SwayFX** | [examples/sway-wiredos.conf](examples/sway-wiredos.conf) | Partial (keybinds & floating rules; no Hyprland IPC/blur rules) |
| **Niri** | [examples/niri-wiredos.kdl](examples/niri-wiredos.kdl) | Partial (keybinds & `open-floating` rule; no Hyprland IPC/blur rules) |

### Uninstalling
```bash
./install.sh --uninstall
./install.sh --uninstall --purge-data   # also removes OCR models and data dir
```

---

## Credits & License

WiredOS is a fork of [Ambxst](https://github.com/Axenide/Ambxst), licensed under the [GNU AGPL v3.0](LICENSE).
PaddleOCR ONNX model weights are downloaded separately with SHA256 verification and are not redistributed in this repository.

Upstream Ambxst credits:
- [outfoxxed](https://outfoxxed.me/) for creating Quickshell and great documentation!
- [end-4](https://github.com/end-4) for his awesome projects.
- [soramane](https://github.com/soramanew) for helping when starting with Quickshell.
- [tr1x_em](https://trix.is-a.dev/) for finding great tools.
- [Darsh](https://github.com/its-darsh) for creating Fabric (which led to Ax-Shell and Ambxst).
- [Mario](https://github.com/mariokhz), [Samouly](https://samouly.is-a.dev/), [Brys](https://github.com/brys0), [Zen](https://github.com/wer-zen), and [kh](https://www.youtube.com/watch?v=dQw4w9WgXcQ) for their support.
- And [you](https://axeni.de/you), the user, for trying out Ambxst!
