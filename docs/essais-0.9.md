# RustSynapse 0.9.0 · Commandes de jeu et mesures du tapis

## Huntsman V3 Pro 1532:02A6

Le clavier a répondu en mode normal (0). Windows expose un contrôleur matériel et un canal de profondeur avec des rapports de 48 octets portant le numéro 11. La lecture de la commande de mode analogique 02:AA a été refusée. La commande de mode manette 02:B8 avait aussi été refusée lors du contrôle précédent.

| Mesure dans l’essai F7 sans sortie | Premier appui | Second appui |
| --- | ---: | ---: |
| Durée reçue par Windows | 123 ms | 605 ms |
| Seuil de 250 ms franchi | Non | Oui |
| Relâchement reçu | Oui | Oui |
| Rapports de profondeur | 0 | 0 |

L’essai enregistre uniquement ce bilan. Le silence du capteur empêche de conclure à une course de zéro millimètre. La double action par maintien fonctionne avec les entrées numériques de Windows. La commande à deux profondeurs demeure conditionnée à la réception de valeurs mesurées. Aucun essai en jeu avec émission de touches n’a été réalisé.

Le [projet AnalogSense](https://github.com/AnalogSense/universal-analog-plugin) signale une dépendance à Synapse sur cette série. [Soup](https://github.com/calamity-inc/Soup/blob/senpai/soup/AnalogueKeyboard.cpp#L311-L314) explique pourquoi le mode pilote peut interrompre la frappe. RustSynapse ne force pas ce mode.

## Manette et Rocket League

ViGEmBus était désactivé et l’est resté. Aucune manette Xbox n’a été branchée pour ces essais. Le logiciel refuse de créer sa manette pour un profil lié à RocketLeague.exe ou quand ce processus est détecté. Il retire sa propre manette si le jeu associé perd le premier plan. Windows peut encore présenter le contrôleur HID intégré au clavier. L’ordre réel des joueurs dans Rocket League n’a pas été testé.

## DeathAdder V2 Pro 1532:007D · micrologiciel 2.04

Deux lectures des cinq registres de suivi avec chaque sélecteur 00/04 et 01/04 sont concordantes. Aucun seuil exploitable n’est annoncé. La paire initiale 00/00 a déjà été refusée à l’écriture. Une hauteur différente risquerait donc de ne plus permettre le rétablissement demandé. Le réglage matériel est protégé. Les [commandes publiques du capteur](https://github.com/geezmolycos/razerqdhid/blob/main/docs/cmd_sensor-en.md) distinguent le réglage de distance et l’étalonnage sur tapis.

L’assistant a été ouvert sur la DeathAdder en sans-fil, à 1 600 DPI, pour un trajet horizontal de 100 mm puis annulé avant la mesure. Aucun déplacement de référence, passage sur cales ou ajustement physique des DPI n’a été effectué. La correction est une estimation à confirmer sur le tapis.

## Vérifications finales

Le 27 décembre 2026, RustPilot a confirmé que la version 0.9.0 était ouverte sur le profil Bureau, sans session de jeu, mesure ou commande en attente. L’exécutable vérifié porte l’empreinte SHA-256 `f46fcf60667f53ba72302c74ec91721a31cb193e5142fc957e5c09276601fff0`.

- RustSynapse a passé 271 tests automatisés. Les trois essais interactifs réservant des raccourcis ou envoyant des frappes sont restés désactivés. Le formatage et Clippy ont réussi. Les 14 tests de RustPilot ont réussi.
- Les douze simulations dans la version installée couvrent les deux durées d’appui relevées sur F7, deux profondeurs fictives, les quatre directions du stick et les quatre commandes de conduite. Chaque scénario a retrouvé le neutre au relâchement. Aucune touche ni commande de manette n’a été envoyée.
- Les 166 affectations et 104 seuils du clavier, les 20 affectations de la souris, Snap Tap, la mémoire des macros, les trois éclairages, les paramètres du capteur et le mode du clavier correspondent au relevé initial. Aucun journal de restauration en attente.
- La DeathAdder reste sur la mémoire 1, avec 1 600 DPI sur les deux axes, 1 000 Hz, cinq paliers, une veille à 300 secondes et un avertissement de batterie à 5 %. Les trois appareils conservent le vert fixe #248E1F à 100 %.
- Le fichier de profils local est identique octet pour octet à la copie initiale. La manette virtuelle reste désactivée.

Les contrôles de lecture sont disponibles via les actions RustPilot `checks.depth`, `checks.sensor`, `checks.read` et `checks.status`. L’action `analog.preview` calcule le résultat et le retour au neutre sans ouvrir le pilote. `analog.status` et `mouse.measure.status` donnent l’état des essais.
