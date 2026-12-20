# zvelt amongus

Internal menu for **Among Us** (Windows x64, IL2CPP), written in Rust.

The menu is rendered directly inside the game through a `IDXGISwapChain::Present`
hook (Direct3D 11 + imgui). The DLL is injected with the bundled injector.

## Build

Requirements: Rust stable (MSVC toolchain), Visual Studio C++ Build Tools,
Windows 10/11 x64.

```bat
build.bat
```

or:

```bat
cargo build --release
```

Outputs:

- `target\release\among_us.dll` - the injected menu
- `target\release\among_us_injector.exe` - the injector

## Usage

1. Launch Among Us
2. Run `among_us_injector.exe`
3. Press **Left Shift** to open / close the menu

## Features

- Role reveal (Player / Role tabs)
- Full bright (shadows removed)
- Max FOV with adjustable camera size
- Internal D3D11 imgui menu with Player / Role / Visual / World / Other tabs

## Credits

See [CREDITS.md](CREDITS.md).

## License

GPL-3.0 (see [LICENSE](LICENSE)).
