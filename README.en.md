# <img src="assets/RustSynapse.svg" width="40" height="40" alt="" align="absmiddle"> RustSynapse

[Français](README.md) · [Official site](https://devnsanchez.github.io/RustApps/en/#RustSynapse) · [Discussions](https://github.com/devnsanchez/RustApps/discussions) · [Report a bug](https://github.com/devnsanchez/RustSynapse/issues/new?template=bug.md) · [Contribute](CONTRIBUTING.md)

RustSynapse manages supported Razer peripherals on Windows x64. Compare local settings with device readings, edit a profile and review per-device backups. This is an independent project.

![RustSynapse home view with a simulated keyboard, mouse and charging dock](docs/apercus/accueil.png)

Select a device on **Accueil** to edit it individually, or choose multiple devices under **Éclairage synchronisé** to apply a shared lighting effect. You can also prepare a profile while your devices are disconnected.

> **Windows x64** · [Release notes and installers](https://github.com/devnsanchez/RustSynapse/releases/latest)
>
> The installer described in the French guide is unsigned. Check the release notes and SHA-256 checksum before running it. A matching checksum alone does not establish publisher identity. If Windows warns you, stop and keep protection enabled.

![Simulated DeathAdder V2 Pro showing an 800 DPI draft beside a saved profile at 1600 DPI.](docs/apercus/performances.png)

## Compare three sets of settings

1. Open **Souris → Performances** (Mouse → Performance). The draft, saved profile and last USB reading are separate.
2. **Actualiser** (Refresh) reads device values while preserving the draft. **Enregistrer le profil** saves your choices locally.
3. **Appliquer à la souris** sends settings to the mouse. Confirm the detected model and back up the original settings before any write.

[See the narrow layout](docs/apercus/performances-compact.png)

## Requirements and limits

Device support varies by model and connection. Disconnection and restore behaviour need testing per model. Never share a backup archive. See the [original RustSynapse project](https://github.com/Drumkill/RustSynapse/tree/v0.3.0).

## Give feedback without installing

In the [performance preview](docs/apercus/performances.png), which value is saved on the PC and which is a draft? [Share your answer in RustApps Discussions](https://github.com/devnsanchez/RustApps/discussions) and mention **RustSynapse**. English and French are both welcome.

Check the version in the release notes before testing an upgrade. For a code change, see the [build instructions in French](README.md#sources-et-vérifications) and the [contribution guide](CONTRIBUTING.md).

[Privacy](PRIVACY.md) · [Report a security issue privately](SECURITY.md) · [License](LICENSE)
