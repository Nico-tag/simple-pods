<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
    <img src="docs/images/logo.svg" alt="Simple-pods" height="52">
  </picture>
</p>

<h1 align="center">AirPods to your PC.<br>And back to your iPhone.</h1>

<p align="center">One button each way, from the Windows 11 notification area.<br>Free and open source. No dongle, no driver, no account.</p>

<p align="center">
  <a href="https://github.com/Nico-tag/simple-pods/releases"><img src="docs/images/download.svg" alt="Download for Windows 11" height="48"></a>
</p>

<p align="center"><sub>Beta · Windows 11 on ARM64 and x64 · <a href="LICENSE">GPL-3.0</a></sub></p>

![Three windows of the app: connected with Hand Back to iPhone, the card that appears when the case opens, and the settings](docs/images/hero.png)

> [!IMPORTANT]
> **This is a beta.** It has been tested on one Windows on ARM laptop with one pair of AirPods Pro 3. The x64 build has never run on a physical PC, and no other model has been tested. [Test reports are welcome](CONTRIBUTING.md).

## How it works for you

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/steps-dark.png">
  <img src="docs/images/steps-light.png" alt="Four states of the window: in use by another device with Connect, connected with Hand Back to iPhone, handing back, and your other device has them">
</picture>

**Connect** brings the AirPods to the PC, with the case open or the AirPods already in your ears. **Hand Back to iPhone** releases them so that the iPhone can take them again. Putting them in the case or closing the laptop does the same.

<table>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/card-dark.png"><img src="docs/images/card-light.png" alt="The card with the battery of the AirPods and the case"></picture></td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.png"><img src="docs/images/settings-light.png" alt="The settings"></picture></td>
</tr>
<tr>
<td><b>Open the case, see the battery.</b> A card appears next to the clock.</td>
<td><b>Everything automatic has a switch.</b> Light, dark, or as Windows is set.</td>
</tr>
</table>

<sub>The app's own windows, with demo data.</sub>

## Features

| | What it does | Default |
|---|---|---|
| Ear detection | Pauses when you take an AirPod out and resumes when you put it back | On |
| Battery card | Left, right and case, when the case opens next to the PC | On |
| Hand back when this PC sleeps | Also when it shuts down | On |
| Take back when it wakes | Returns the AirPods to the PC if they were there before it slept, they are in your ears, and the iPhone is neither playing nor in a call | Off |
| Take when something plays here | Connects when music or a video starts. Never for a microphone, and never while the iPhone is playing or in a call | Off |
| Auto hand back | After a set time without activity or sound | Off |

## Requirements

- Windows 11, on ARM64 or x64
- Bluetooth, and AirPods already paired in Windows
- No other AirPods utility running, because two of them would react to the same pair

## Installation

1. Pair the AirPods in Windows: **Settings > Bluetooth & devices > Add device**. If none are paired yet, the app shows the steps.
2. Download the installer from [Releases](https://github.com/Nico-tag/simple-pods/releases): `arm64` for Snapdragon PCs, `x64` for Intel and AMD PCs.
3. Open it and select **Install**. It installs for the current user only.

The installer is not signed yet, so Windows may show a SmartScreen warning. To continue, select **More info**, then **Run anyway**. Smart App Control may block the app altogether. Turning that protection off for this app is not recommended.

To uninstall, go to **Settings > Apps > Installed apps > Simple-pods > Uninstall**. Settings and the log remain on the PC; [PRIVACY.md](PRIVACY.md) says where they are.

## Limitations

- **Connecting** usually takes a few seconds. It can take up to half a minute when Windows is slow.
- **Handing back** depends on the iPhone, which can take up to 20 seconds and sometimes has to be told to connect by hand. AirPods that have just arrived stay on the PC for at least 16 seconds, because iPhones often miss an earlier release.
- **Ear detection** often works with only one AirPod. While music plays, one of them reports for both.
- **Calls:** the app cannot see an iPhone ringing while the PC has the AirPods. Select **Hand Back to iPhone** first.
- **After waking,** Windows sometimes connects the AirPods by itself. They then stay on the PC until you select **Hand Back to iPhone**.
- **Bluetooth during sleep:** if the AirPods go into the case just before a laptop goes to sleep, the app turns Bluetooth off until the laptop wakes. A Bluetooth mouse or keyboard cannot wake it during that time.
- **Noise control** and other AirPods settings are not available. Windows allows them only through a driver.

## Supported models

| Model | Status |
|---|---|
| AirPods Pro 3 | Tested with one pair |
| Other AirPods, AirPods Max and Beats headphones | Implemented from public information, not tested |

[MODELS.md](MODELS.md) has the full list. To report on another model, use the [model report form](https://github.com/Nico-tag/simple-pods/issues/new?template=model_report.yml).

## Under the hood

AirPods broadcast short Bluetooth messages about their battery, their case and whether a device is using them. Simple-pods reads those messages and asks the Windows audio driver to connect or release the AirPods. It reports a hand back as complete only when the AirPods say that another device has them.

The app is written in Rust and TypeScript with [Tauri](https://tauri.app). Its tests run against simulated AirPods and recordings from real sessions. [app/README.md](app/README.md) explains how to build it.

## Privacy

Simple-pods has no account and no telemetry, and it makes no network requests of its own. Settings and a log stay on the PC. A bug report goes through your browser, never from the app itself. See [PRIVACY.md](PRIVACY.md).

## Development

Simple-pods is designed, directed and tested by Nicolás Tagliabue, an industrial designer. The code was written by Claude, Anthropic's AI model. Independent code review is welcome.

## Contributing and support

In the app, **Settings > Report a bug or an idea** opens a [form](https://tally.so/r/zEZLVg) in your browser. Your description and the last part of the log are already filled in, with your name and the names of your PC and AirPods taken out. The form needs no account and is not public. If you prefer GitHub, open an [issue](https://github.com/Nico-tag/simple-pods/issues/new/choose), which everyone can read. [CONTRIBUTING.md](CONTRIBUTING.md) describes what helps most, and [SECURITY.md](SECURITY.md) how to report a vulnerability privately.

## Related projects

[PodPC](https://github.com/jallkay/PodPC) offers automatic switching and noise control. MagicPods and WPods offer noise control. The projects whose published findings made this one possible are credited in [NOTICE.md](NOTICE.md).

## Licence

Copyright © 2026 Nicolás Tagliabue. Simple-pods is free software under the [GNU General Public License, version 3](LICENSE) or later. You may use, change and share it. Anyone who distributes it, changed or not, has to provide the source under the same licence. It comes with no warranty. Third-party components are listed in [app/THIRD-PARTY.txt](app/THIRD-PARTY.txt).

AirPods, Beats and iPhone are trademarks of Apple Inc., registered in the U.S. and other countries and regions. Simple-pods is an independent project and has not been authorized, sponsored or otherwise approved by Apple Inc.
