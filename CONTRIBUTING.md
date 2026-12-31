# Contributing

## Test reports

Test reports are the most useful contribution during the beta, in this order:

1. **Any x64 PC.** That build has never run on a physical PC.
2. **Any model other than AirPods Pro 3.**
3. **A desktop PC, or a different Bluetooth adapter.**

A test takes about ten minutes:

1. Install the app and open the AirPods case next to the PC. Compare the battery levels with the iPhone.
2. Select **Connect** and play something.
3. Wait 20 seconds, then select **Hand Back to iPhone** and play something on the iPhone.
4. Connect again, take one AirPod out and put it back. Repeat with the other one.
5. Put the PC to sleep, and check that the iPhone can take the AirPods.

Send the result with the [model report form](https://github.com/Nico-tag/simple-pods/issues/new?template=model_report.yml). A report that everything worked is as useful as one that it did not.

## Bug reports

In the app, choose **Settings > Report a bug or an idea**, one problem per report. It opens a form with your description and the last part of the log filled in. The form needs no account and is not public. If you are asked for the full log, **Settings > Save the log** saves it. On GitHub, use the [bug report form](https://github.com/Nico-tag/simple-pods/issues/new?template=bug_report.yml) instead; everyone can read it. The log usually shows the cause. Read a saved log before attaching it, and never attach `settings.json`. [PRIVACY.md](PRIVACY.md) says what the log contains.

## Code

Please open an issue before starting anything larger than a small fix. [app/README.md](app/README.md) covers the build. The tests need no Windows PC and no AirPods. On Ubuntu 24.04:

```bash
sudo apt-get install libgtk-3-dev libwebkit2gtk-4.1-dev
cd app/ui && npm ci && npm run build && npm test
cd .. && cargo test --workspace
```

- Do not run `cargo fmt`. The code has its own line style.
- Add a test that fails without your change.
- Say in the pull request what you tested with real AirPods and what only with the simulation.
- Name the source and licence of any code you did not write. It has to be compatible with GPL-3.0. So far no code was copied from other AirPods projects; the facts learned from them are credited in [NOTICE.md](NOTICE.md).

Contributions are accepted under the [GPL, version 3 or later](LICENSE). AI-assisted contributions are welcome if you have reviewed them and say so.
