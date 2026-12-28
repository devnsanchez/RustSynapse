# RustSynapse 0.4.0 · Contrôles sur ce PC

## Lectures matérielles

L’inventaire Windows a regroupé les interfaces multiples en trois appareils. Le diagnostic ne publie ni chemin HID complet ni numéro de série.

| Modèle | État relevé avant le test | État relu après restauration |
|---|---|---|
| DeathAdder V2 Pro 007D | Fixe #94F75A à 33 %, 1 600 × 1 600 DPI, 1 000 Hz | Identique |
| Huntsman V3 Pro 02A6 | Spectre à 100 %, mode jeu désactivé | Identique |
| Mouse Dock Chroma 007E | Spectre à 100 % | Identique |

Les trois appareils ont accepté et renvoyé la couleur fixe #1EADD1, sans changement de luminosité. Sur le clavier, un essai d’animation a reçu les acquittements de cinq images de six lignes. Le retour à l’effet initial a été vérifié sur chaque appareil avant de passer au suivant. Les acquittements et les relectures ne mesurent pas la lumière réelle des LED.

Sur le Huntsman, les 104 touches analogiques ont renvoyé leurs seuils. Les deux couches des 83 affectations proposées ont répondu. Les contrôles préalables autorisent 77 de ces affectations et protègent les six restantes. La touche Z a indiqué une activation à 2,0 mm et Rapid Trigger désactivé. Snap Tap était désactivé sur Q et D. Le récepteur de la DeathAdder ne distingue pas suffisamment les deux couches pour autoriser l’écriture de l’affectation en mémoire.

Aucun changement des touches, de Snap Tap, de Rapid Trigger, des DPI ou de la fréquence pendant ces essais. Les écritures correspondantes sont testées par simulation. Les lectures ne démontrent ni la persistance après redémarrage ni la prise en charge des macros par un jeu.

## Vérification logicielle

Les 145 tests automatiques passent, dont 44 pour la bibliothèque et 101 pour l’application. Le contrôle complémentaire de réservation et de libération de Ctrl+Alt+Maj+F24 a réussi séparément, sans injection de frappe. Le formatage et Clippy passent également.

La suite Rust couvre les trames, la détection des doublons, les cas de déconnexion simulés, les erreurs, le retour arrière, les profils, les macros, les interactions egui, les confirmations et la séparation entre éclairage et performances. Le test interactif de réservation de Ctrl+Alt+Maj+F24 est exclu par défaut. Le diagnostic de lecture se lance interface fermée avec `cargo run --release --locked --bin probe -- --all-keys`.

Les [contrôles historiques de la version 0.3.0](verification.md) restent séparés de cette campagne. Les tests de cette version n’ont pas impliqué de débranchement physique ni de jeu en cours.

## Références techniques

- [OpenSynapse, seuils et Rapid Trigger](https://github.com/A1mAssist/OpenSynapse/blob/11bd494e2ae88a85f68acab33d2946f093cef8df/src/OpenSynapse.Windows/Protocols/RazerAnalogKeyProtocol.cs)
- [OpenSynapse, affectations](https://github.com/A1mAssist/OpenSynapse/blob/11bd494e2ae88a85f68acab33d2946f093cef8df/src/OpenSynapse.Windows/Devices/RazerHidDeviceService.Mapping.cs)
- [OpenSynapse, Snap Tap](https://github.com/A1mAssist/OpenSynapse/blob/11bd494e2ae88a85f68acab33d2946f093cef8df/src/OpenSynapse.Windows/Devices/RazerHidDeviceService.SnapTap.cs)
- [OpenRazer, accessoires](https://github.com/openrazer/openrazer/blob/master/driver/razeraccessory_driver.c) et [claviers](https://github.com/openrazer/openrazer/blob/master/driver/razerkbd_driver.c)
- [Huntsman V3 Pro, documentation Razer](https://www.razer.com/gaming-keyboards/razer-huntsman-v3-pro)

Les visuels des fiches de ce PC proviennent de l’assistance Razer. Les marques et visuels restent la propriété de leurs titulaires. [Huntsman](https://dl.razerzone.com/src2/13671/13671-1-en-v2.png), [DeathStalker](https://dl.razerzone.com/src/6118/6118-1-en-v1.png), [DeathAdder](https://assets.razerzone.com/eeimages/support/products/1714/comp_1_00000.png), [Mouse Dock](https://assets.razerzone.com/eeimages/support/products/1711/1711_-_mouse_dock_chroma.png).
