# Waxtop guide

[Back to the front page](../README.md)

## What it needs

- Windows 10 (version 1803 or later) or Windows 11. One installer covers x64, ARM and 32-bit PCs, and puts in the right version.
- Graphics that support DirectX 11. Most PCs made since about 2012 have them.

There is nothing else to install.

## Installing it

1. [Download the latest installer](https://github.com/Hoyle95/waxtop/releases/latest/download/Waxtop-Setup.exe) and run it. It doesn't need administrator rights.
2. Windows may warn about an unknown publisher, because the installer isn't signed. Choose **More info**, then **Run anyway**.
3. On the last page, choose whether to launch Waxtop now and whether to start it with Windows.

To remove it, uninstall Waxtop from **Settings > Apps > Installed apps**.

## Using it

Click the Waxtop icon by the clock:

- **Colour**: slowly change through every colour, or choose one colour on a wheel. The wax follows as you move around the wheel; Apply keeps the colour and Close puts the old one back.
- **Background**: follow Windows, light or dark. Follow Windows matches the colour of the taskbar.
- **Pause**: freezes the wax where it is. The still picture stays on the desktop, and the graphics card and memory are given back until you resume.
- **Start with Windows**
- **About Waxtop**: the version, and links to send feedback or support the developer.
- **Exit**

With the left button, on the bare desktop (hovering does nothing):

- Press on empty liquid to push blobs away, and drag to stir.
- Hold on a blob to drag it, and let go to throw it. Shake it to break it up; dragged fast, it sheds droplets.
- Pull on the wax along the bottom or top to draw out a strand until a bit comes away, or press into it from outside to push it aside.
- Click a blob, without dragging, to cut it where you click. Both pieces move away from that point: near the edge you slice off a small piece, in the middle you get two halves. Click the pieces to cut them again, down to a smallest size.

## Building it

Needs Rust. This makes `target\release\waxtop.exe` for your own PC:

    cargo build --release

The installer also needs Inno Setup 6, the three Rust targets and Visual Studio's ARM64 build tools. This makes `dist\Waxtop-Setup.exe`:

    rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc i686-pc-windows-msvc
    .\build.ps1

The version comes from `Cargo.toml`. Run the tests with `cargo test --release`, and measure the drawing speed with `cargo test --release speed -- --ignored --nocapture`.

## Command line

| Option | What it does |
| --- | --- |
| `--colour #1e90ff` | One colour, for this run only |
| `--lap 6` | Minutes to go through every colour; `0` keeps one colour |
| `--blobs 16` | How much wax on a widescreen monitor, 1 to 40; other shapes get more or less to match |
| `--each` | A separate lamp on each monitor, even when they line up |
| `--quality 50` | Percent of full sharpness, 10 to 100. Without it, Waxtop chooses |
| `--card 1` | Which graphics card draws, counting from 0 |
| `--no-mouse` | Ignores the mouse |
| `--fps 30` | Pictures a second. It goes up to 60 while you play with the wax |
| `--mode dark` | `dark` or `light`; without it, uses the choice in the menu |
| `--classic` | A simpler, flat look |
| `--preview FILE.bmp` | Saves one picture instead of starting; `--at SECONDS` picks the moment |
| `--startup on` | `on` or `off`: start with Windows |
| `--stop` | Closes the running copy |

## How it behaves

- Monitors side by side at the same height share one lamp, so wax drifts from one to the next. Monitors stacked, turned upright or of another height each have their own.
- If you add, remove or rearrange monitors, it sets itself up again.
- It draws 30 pictures a second, and 60 while you play with it.
- On a slow graphics card it draws less sharply to stay light, and sharpens again when there is time. Without a usable graphics card it shows a still picture.
- It stops on a monitor covered by a full-screen window and on the lock screen, and slows to 2 a second where solid windows hide the whole desktop.
- Settings are kept in the registry under `HKEY_CURRENT_USER\Software\Waxtop`. Uninstalling removes them.
