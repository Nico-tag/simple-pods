# Sources and licences

Simple-pods is written for this project and available under the GNU General Public License, version 3 or later. This is what was learned from others:

| Project | Licence | Used for |
|---|---|---|
| AirPodsDesktop, librepods, capod, OpenPods, apple_bleee | GPL-3.0 | Facts only: what each byte of the broadcast means, model numbers (`MODELS.md`). No code was copied |
| furiousMAC/continuity | GPL-2.0 | Facts only: the same |
| ToothTray | BSD-2-Clause | The idea of the driver request for connect and disconnect |
| earshot, easy-handoff, airpods-windows, airpods-connect, HeadsetSwitch | MIT | Facts: how AirPods behave after a disconnect, timings |
| PodBridge | Apache-2.0 | Facts: model numbers |

Built with: Tauri (MIT or Apache-2.0), windows-rs (MIT or Apache-2.0), Vite and TypeScript (MIT and Apache-2.0, for building only), serde (MIT or Apache-2.0).

Included in the app: the typeface **Inter** (SIL Open Font License 1.1, text in `app/ui/public/licenses/Inter-OFL.txt`).

Made for this project: the 3D case and buds (`app/ui/models/`, shapes written as formulas and turned into meshes), their light, the flat drawings of headphones and neckbands, all icons and all animations. A screen recording of an iPhone was measured for proportions, timing and light; no picture from it is in the app or in this repo. Nothing was generated with an AI image or video service.

AirPods, Beats and iPhone are trademarks of Apple Inc., registered in the U.S. and other countries and regions. Simple-pods is an independent project and has not been authorized, sponsored or otherwise approved by Apple Inc.
