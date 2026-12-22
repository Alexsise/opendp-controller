# OpenDP Controller

An independent controller for Dark Project peripherals. This project is unaffiliated with Dark Project.

> [!NOTE]
> OpenAI Codex wrote most of the Rust code, analyzed the USB captures, and wrote the automated tests. The project maintainer directed development, collected the captures, and tested the controller on a physical KD21A numpad.

## Run the app

On x64 Windows with Rust and Cargo installed, run this from the project directory.

```powershell
cargo run --release
```

Run the same command each time. Cargo rebuilds when needed.

Connect the KD21A numpad and close the vendor app. Click **Rescan** if needed, edit the lighting settings, then click **Apply to numpad** to send them.
For a single color, turn off **Colorful** and choose **Pick color**. The editor automatically remembers valid edits for each effect across restarts, even before Apply. These are local preferences and may differ from live lighting. Preferences and custom palette colors are stored in `%LOCALAPPDATA%\OpenDP Controller\kd21a.toml`. Only **Apply to numpad** replaces the current lighting, including changes made with shortcuts.
