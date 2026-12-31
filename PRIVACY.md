# Privacy

Simple-pods has no account, no telemetry and no automatic error reporting. It makes no network requests of its own. Its windows are drawn by Microsoft Edge WebView2, a Windows component covered by Microsoft's own privacy terms.

## What is stored on your PC

Both files are in `%LOCALAPPDATA%\io.github.simple-pods\`.

| File | Contents |
|---|---|
| `settings.json` | Your choices, and which paired AirPods to use. It also holds the AirPods' encryption keys if you added them by hand. **Never share this file.** |
| `simple-pods.log` | Times, the state of the AirPods, what the app did, whether sound or a microphone was in use, which programs were paused, and activity signals broadcast by an iPhone next to the PC |

The log does not record sound or what you type. Bluetooth addresses are shortened, and the name of your AirPods is left out. When the log reaches 512 KB, a new one starts and one older file is kept.

## What the app observes

- Bluetooth messages that nearby Apple and Beats devices broadcast
- Whether sound is playing or a microphone is in use, for pausing and for the automatic switches
- How long the PC has been idle, for **Auto hand back**. Windows provides this as a single number
- That a mouse button was pressed, while the battery card is open, so that a click elsewhere closes it

## Reporting a bug

**Settings > Report a bug or an idea** shows a text field and the log. The app itself sends nothing and saves no file. It opens a [form](https://tally.so/r/zEZLVg) in your browser. The address of that page carries your text, the app version, the Windows build, the headphone model and the last part of the log, about 7,000 characters, so that the form is already filled in.

This means two things:

- Tally receives all of that when the page opens, before you submit. Read the log in the app's window first; it is shown there. In the form you can still change or delete any of it before you submit.
- The address, with everything in it, stays in your browser's history until you delete it.

The full log is optional. **Settings > Save the log** saves it as a file that you can attach.

In the report and in the saved log, your Windows user name, the name of the PC and the names of your AirPods are replaced, and Bluetooth addresses are shortened. Programs that were paused are named. Read a saved log before you attach it.

- **The form** is run by [Tally](https://tally.so), a Belgian company, which stores what you submit in Europe. According to Tally, IP addresses are not stored with reports. Reports are not public. The maintainer reads them and may use an AI assistant, Claude by Anthropic, to do so; it then receives the text, the log, any file you attached and your e-mail address if you left one. Reports are used to fix the app and to answer you. The maintainer deletes them by hand when they are no longer needed, and Tally may keep deleted reports in its trash for up to 90 days.
- **Issues on GitHub** are public. Remove anything from the log that you do not want to publish.

## Removing your data

Uninstalling leaves the folder above in place. Delete it by hand to remove your settings and the log.
