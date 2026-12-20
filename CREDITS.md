# Credits / references

`zvelt amongus` is an original Rust implementation, but its features and
techniques were designed after reading these open-source Among Us menus:

| Project | Author | Language | What it was used for |
| --- | --- | --- | --- |
| [AmongUsMenu](https://github.com/BitCrackers/AmongUsMenu) | BitCrackers | C++ (internal DLL) | Internal D3D11/ImGui menu architecture, `WorldToScreen` orthographic projection, ESP box/name/tracer rendering |
| [TenkaiMenu](https://github.com/fugodev/TenkaiMenu) | fugodev | C# (BepInEx) | ESP/nametag/tracer feature ideas, tab organisation |
| [AeroMenu](https://github.com/Aero-Apex/AeroMenu) | Aero-Apex | C# (BepInEx) | UI and feature organisation |
| [Menace-Menu](https://github.com/omqitzrlyjames/Menace-Menu) | omqitzrlyjames | C# (BepInEx) | UI and feature organisation |

All four projects are licensed under the GNU General Public License v3.0.
No source code from them is copied into this repository: only ideas,
mathematical projections and public field/method knowledge were reused.
If you ever copy actual code from one of these projects, this project must
also be distributed under GPL-3.0.
