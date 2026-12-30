# RustSynapse 1.0.0 · validation de la candidate

Essais isolés sur Windows x64, en compilation optimisée, avec des périphériques fictifs. La qualification matérielle et la publication restent en attente.

## Défauts corrigés depuis la 0.10.10

| Gravité | Scénario et cause | Correction et contrôle |
|---|---|---|
| Majeure | Après un maintien temporaire des DPI, une seconde détection pouvait attribuer à la restauration la lecture d’une autre souris. Une erreur pouvait laisser continuer une opération sur ses réglages. | La restauration relit la souris par sa connexion initiale. Un échec invalide les DPI affichés et interrompt l’opération enchaînée. Les tests injectent un identifiant différent, une erreur puis une bonne lecture. Un test dédié vérifie l’annulation de l’accès mémoire avant ouverture. |
| Majeure | Une lecture de souris sans valeur Y pouvait produire une sauvegarde en recopiant X. | Les deux axes et la fréquence doivent avoir été lus. Le test de récupération vérifie le refus de la sauvegarde et l’intégrité du profil. |
| Modérée | Le brouillon pouvait sembler conforme à la lecture USB alors que seul X était identique, ou qu’une mesure manquait. | La page Performances distingue les écarts de fréquence, d’axes et les lectures incomplètes. Cinq cas de comparaison vérifient le libellé et l’absence de commande. |

## Rendus et mesures

Le scénario `ui_tests::performance::render_mouse` dessine la page à 960 × 635 et 1 240 × 800 en mémoire. Le test `dpi_controls_remain_visible_at_windows_scales` vérifie les limites et le découpage du diagnostic et des trois actions à 100, 125, 150, 175 et 200 %.

Le test `ui_tests::performance::measure_frames` utilise le même brouillon et les mêmes mesures USB fictives avant et après la modification de la page. Pour chaque version, trois séries de 12 images de chauffe et 120 images mesurées à 1 240 × 800. Les durées incluent la mise en page, la préparation des triangles et le rendu logiciel.

| Durée sur la page souris | Référence | Après modification |
|---|---:|---:|
| Médianes des trois séries | 185, 145, 135 µs | 140, 132, 208 µs |
| Médiane des trois 95ᵉ centiles | 267 µs | 247 µs |
| Images au-delà de 16,67 ms | 0 sur 360 | 0 sur 360 |

La médiane des médianes passe de 145 à 140 µs. La dispersion entre séries dépasse cet écart. Ces mesures portent sur le rendu de la page et précèdent l’intégration finale de l’icône et du numéro de version.

## À vérifier avant diffusion

Sur banc dédié, contrôler la restauration par modèle, connexion, micrologiciel et mémoire active, avec débranchement et conflit logiciel. Vérifier la réouverture d’une archive sur son appareil d’origine et le refus d’une archive altérée. Mesurer aussi le démarrage, la mémoire et le CPU au repos et en activité. Tester sur poste jetable l’installation du MSI signé et horodaté, la migration et la récupération après interruption.
