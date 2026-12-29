# RustSynapse 0.10.7 · mesures locales de performance

## Périmètre

Comparaison du code de départ `2a1c96b` et de la variante optimisée sur la même machine. Ryzen 5 5600X, 32 Gio, Windows 11 build 26200, Rust 1.101.0, profil Cargo release, egui 0.34 et rendu logiciel BGRA. Rendu en mémoire à 1 240 × 800, échelle 1, sans fenêtre, sans entrées natives et sans périphérique. Les photos et la définition du clavier restent identiques.

Le test de rendu utilise les pages de l’application avec des données synthétiques de souris, clavier et dock. L’horloge egui avance de 1/30 s par image, indépendamment du temps réel. Chaque série comprend 12 images de chauffe et 120 images mesurées. Le chronomètre couvre la construction des widgets, la tessellation et le remplissage du tampon. Le test représente le coût d’un rafraîchissement demandé, y compris les rafraîchissements identiques. Une page immobile n’est pas repeinte en boucle en usage normal.

Les résultats excluent la présentation Windows, les échanges USB, la charge globale du PC et la latence des entrées. Le poste exécutait également des compilations, susceptibles d’allonger les mesures isolées. Les durées ne permettent pas de déduire une fréquence d’affichage ou un pourcentage d’utilisation du processeur.

## Mesures

### Temps par image en millisecondes

Trois séries par version et par page, dans l’ordre A, B, B, A, A, B. A désigne la référence, B la version optimisée. Chaque paire présente la valeur initiale puis la valeur optimisée. Pour chaque percentile, on prend la médiane des trois séries. Le maximum et le nombre d’images dépassant le repère de 16,67 ms portent sur les 360 observations par version. Ce repère sert à comparer les distributions. La cadence réelle de l’aperçu reste inchangée.

| Page | Médiane | P95 | P99 | Maximum | Au-delà de 16,67 ms |
|---|---:|---:|---:|---:|---:|
| Accueil inchangé | 6,222 → 0,271 | 15,077 → 0,718 | 66,605 → 1,238 | 186,738 → 12,185 | 24 → 0 |
| Profils inchangés | 2,474 → 0,294 | 4,265 → 0,691 | 17,055 → 1,283 | 80,044 → 3,594 | 4 → 0 |
| Studio animé, arc-en-ciel | 29,418 → 15,282 | 112,277 → 38,746 | 159,314 → 42,240 | 263,888 → 374,448 | 360 → 138 |
| Clavier inchangé | 10,839 → 0,227 | 176,366 → 0,417 | 310,674 → 0,782 | 491,519 → 1,821 | 48 → 0 |

Le gain principal vient du dessin des pixels. Pour le Studio, la médiane de cette étape passe de 28,835 à 14,613 ms. Les médianes de temps total des trois séries vont de 28,796 à 30,937 ms avant et de 15,042 à 15,741 ms après. Le pire échantillon de Studio est plus long après optimisation. La forte dispersion pendant les compilations empêche de conclure à une réduction de tous les à-coups.

### Validation de la bibliothèque

Trois séries par version. Deux noms de programmes par profil, cinq validations de chauffe puis 31 lots de 1 000, 10 ou 1 validations selon la ligne. Les médianes incluent les vérifications de règles et de profils, hors accès disque.

| Données synthétiques | Avant | Après |
|---|---:|---:|
| 1 profil sans macro | 1,189 µs | 0,655 µs |
| 12 profils et 32 macros | 732,36 µs | 62,83 µs |
| 128 profils et 128 macros | 44,398 ms | 0,413 ms |

### Calculs isolés

| Travail mesuré | Médiane initiale | Médiane optimisée |
|---|---:|---:|
| Composition de la scène par défaut | 1,807 µs | 0,406 µs |
| Composition de trois calques opaques | 4,987 µs | 0,369 µs |
| Composition de trois calques à 100 %, 52 % et 78 % | 5,045 µs | 3,530 µs |
| Animation Vague, calcul et composition | 8,243 µs | 5,489 µs |
| Comparaison de 256 noms de processus | 58,168 µs | 1,943 µs |
| Recherche sans correspondance, 4 profils de 2 programmes | 818 ns | 27 ns |
| Recherche sans correspondance, 128 profils de 32 programmes | 497,875 µs | 27 ns |

Studio utilise 41 lots de 1 000 calculs après un lot de chauffe. Pour les noms de processus et de programmes, le tableau donne la médiane des médianes de trois passages de 100 lots après 10 lots de chauffe. Les programmes sont synthétiques. Ces deux derniers tests excluent l’énumération Windows et la création de l’index.

### Mémoire des images

Chaque texture de clavier Huntsman recadrée contient 2 048 × 640 × 4 octets. Les tests comptent les textures chargées lors de la première visite et des changements de mode.

| Usage | Avant | Après |
|---|---:|---:|
| Photo seule | 15 Mio | 5 Mio |
| Éclairage seul | 15 Mio | 10 Mio |
| Les deux modes déjà ouverts | 15 Mio | 15 Mio |

Le décodage de la photo RVB complète de 2 048 × 1 203 évite également un tampon RGBA temporaire de 9,40 Mio. Ces volumes sont calculés à partir des dimensions des images et excluent le cache de dessin, les autres textures et le reste de la mémoire du processus.

## Modifications et limites

- `src/desktop/paint.rs` compare exactement les primitives et les rectangles de découpe. Une image complète est réutilisable uniquement si le tampon contient la dernière présentation. Une animation sur une grande photo fixe peut réutiliser un fond supplémentaire limité à 16 Mio, soit 3,78 Mio à la taille testée. Les changements de textures, d’échelle et de taille invalident la réutilisation. La mise en arrière-plan libère ce fond et les primitives mémorisées.
- `src/desktop.rs`, `src/main.rs` et `src/updates.rs` permettent de traiter les événements et les contrôles de session sans construire la plupart des pages masquées. Les essais, la détection et les panneaux qui suivent les entrées conservent leurs contrôles de sécurité.
- `src/product/keyboard.rs` prépare séparément la photo et les deux couches d’éclairage du clavier. Au premier passage dans l’autre mode, le décodage de l’image est répété une fois. Lorsque les deux modes ont servi, les trois textures restent disponibles.
- `src/studio.rs` évite les interpolations inutiles aux opacités extrêmes. Les couleurs intermédiaires suivent le même calcul.
- `src/profiles.rs`, `src/shortcuts.rs` et `src/assignments.rs` mutualisent l’analyse des règles pendant une validation. Chaque profil conserve son contrôle des collisions. Toute nouvelle validation repart des données courantes.
- `src/worker.rs` prépare les associations aux programmes à l’activation et compare directement les noms de processus UTF-16. La recherche gagne du temps en échange d’un index en mémoire tant que les profils automatiques sont actifs. Les délais de confirmation et les contrôles de conflit matériel restent en place.

## Reproduction sans bureau

Depuis la racine du projet, en PowerShell, exécuter chaque mesure séparément. Conserver les filtres précis pour les mesures, car d’autres tests ignorés sont interactifs.

```powershell
cargo test --release --locked --offline --jobs 2 --bin rustsynapse ui_tests::performance::measure_frames -- --exact --ignored --nocapture --test-threads=1
cargo test --release --locked --offline --jobs 2 --bin rustsynapse profiles::tests::benchmark_profile_validation -- --exact --ignored --nocapture --test-threads=1
cargo test --release --locked --offline --jobs 2 --bin rustsynapse worker::tests::profile_worker_lookups -- --exact --ignored --nocapture --test-threads=1
cargo test --release --locked --offline --jobs 2 --lib studio::tests::bench_studio_composite -- --exact --ignored --nocapture --test-threads=1
```

## Vérifications et retour arrière

`cargo test --release --locked --offline --jobs 2 -- --test-threads=2` a validé 105 tests de bibliothèque et 207 tests de l’application. Les quatre mesures ont été exécutées séparément. Trois tests interactifs Windows sont restés désactivés.

Les contrôles incluent la comparaison pixel par pixel avec le rendu direct sur les pages fixes et animées, la perte du contenu du tampon, le redimensionnement, la suspension, le retour au premier plan simulé en mémoire et la fermeture avec brouillon. Les tests de couleurs vérifient les photos et les 101 niveaux d’opacité. Les tests de profils vérifient notamment les collisions de raccourcis et les règles invalides. Aucun essai sur le bureau, avec une vraie fenêtre ou sur le matériel USB.

La compilation release, le contrôle du format et Clippy sur toutes les cibles avec les avertissements traités en erreurs ont réussi. L’installation locale conserve le numéro 0.10.7. Les empreintes SHA-256 confirment que l’exécutable installé correspond à la compilation et que la sauvegarde contient l’exécutable précédent. Le fichier des profils est resté identique.

Pour revenir à la version locale précédente, utiliser la restauration RustPilot avec l’identifiant fourni lors de l’installation. Le manifeste vérifie que l’exécutable n’a pas été modifié entre-temps. Les profils et les préférences restent indépendants de ce remplacement.
