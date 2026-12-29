# Visuels hors ligne de RustSynapse 0.10.9

## Distribution

RustSynapse dessine les 105 touches AZERTY et les zones de commande à partir des coordonnées des éditeurs. Les légendes font partie de la texture fixe du clavier. Une bande sous chaque touche indique la couleur du Studio. Le dessin de la souris reprend les centres de la molette et des boutons latéraux utilisés dans les affectations. Les couleurs, les profils et les commandes USB conservent leurs formats.

Les cinq anciennes photos sortent des nouvelles archives de sources et des exécutables. Le script de fabrication vérifie le contenu de `sources.zip`. Les fichiers présents dans des publications antérieures restent distincts de cette mise à jour.

L’application peut aussi lire des visuels locaux déjà disponibles avec les autorisations nécessaires. Leur dossier est `%LOCALAPPDATA%\RustSynapse\visuels`, ou `visuels` dans le dossier personnalisé par `RUSTSYNAPSE_HOME`. Les noms reconnus sont `deathadder.png`, `deathstalker.png`, `dock.png`, `huntsman.png` et `huntsman-top.jpg`. Les tailles et empreintes SHA-256 de `src/product/art.rs` correspondent aux modèles calibrés. Un fichier absent ou différent laisse le dessin intégré actif. Le premier accès met le résultat en cache pour la session. Une nouvelle ouverture relit le dossier. Aucun transfert réseau ni changement de profil.

## Mesures isolées

Sous Windows x64, Rust 1.101.0, profil release, une série de 12 images de chauffe et 120 images mesurées à 1 240 × 800 par version. Le scénario utilise le Studio animé avec l’effet arc-en-ciel, la configuration synthétique de `ui_tests::performance::measure_frames` et le rendu logiciel en mémoire. La référence 0.10.8 utilise la photo intégrée. La 0.10.9 utilise les illustrations par défaut.

| Durée du rendu du Studio | Référence | Schéma intégré |
|---|---:|---:|
| Médiane | 13,868 ms | 0,854 ms |
| 95e centile | 59,806 ms | 21,073 ms |
| 99e centile | 123,234 ms | 81,440 ms |
| Maximum | 149,340 ms | 116,457 ms |
| Images au-delà de 16,67 ms | 30 sur 120 | 16 sur 120 |

Le schéma partage une texture de 2 048 × 640 × 4 octets entre l’édition et le Studio, soit 5 Mio de pixels pour ces deux vues. Le rendu photographique conserve ses trois textures après visite des deux modes, soit 15 Mio. Ces volumes excluent les autres visuels, les tampons du moteur et la mémoire du processus. Le premier dessin des schémas mobilise le moteur logiciel à la demande.

La comparaison couvre deux rendus différents. La charge des compilations concurrentes fait varier les durées, surtout les centiles élevés. Le mode photo local conserve son traitement d’origine. La présentation Windows, les périphériques physiques et la consommation globale du PC restent hors du périmètre.

## Reproduction

Depuis un dossier de données de test vide, exécuter les commandes suivantes à la racine du projet. Les tests de rendu utilisent un contexte egui sans fenêtre, avec des périphériques fictifs. L’option `--ignored` doit rester limitée à la mesure désignée.

```powershell
$env:RUSTSYNAPSE_HOME = Join-Path $PWD 'target/test-art-empty'
cargo test --release --locked --bin rustsynapse -- product:: studio_ui::keyboard_preview ui_tests::performance charging_header
cargo test --release --locked --bin rustsynapse ui_tests::performance::measure_frames -- --exact --ignored --nocapture --test-threads=1
```

Pour contrôler le mode facultatif, utiliser un autre dossier de test contenant les cinq fichiers calibrés dans `visuels`, ajouter `$env:RUSTSYNAPSE_TEST_PHOTOS = '1'` dans ce processus puis relancer la première commande. Pour revenir aux dessins, choisir un dossier sans ces fichiers au prochain lancement.
