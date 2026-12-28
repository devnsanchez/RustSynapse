# RustSynapse 0.5.0 · Vérifications du 27 décembre 2026

## Résultats matériels

Essais sur le PC hôte sans Razer Synapse en cours d’exécution. Le profil de départ est Bureau, avec une macro vide sans raccourci. La bibliothèque avant et après essai est identique octet par octet. La version 0.4 bloquait l’enregistrement du brouillon vide. Une séquence provisoire sans déclencheur a permis de sauvegarder le reste de la session, puis elle a été retirée avant les essais.

| Appareil | Essai | Résultat |
|---|---|---|
| Huntsman V3 Pro 02A6 | F7 standard vers F6, puis restauration | F6 relue, puis F7 relue sur les deux couches |
| Huntsman V3 Pro 02A6 | Enregistrement d’une macro F6 maintenue 30 ms, sur F7 | Contenu et affectation relus. Emplacement 1 supprimé. F7 rétablie et relue en Standard et Hypershift |
| Huntsman V3 Pro 02A6 | Comparaison avant et après | 83 affectations avec leurs deux couches et 104 seuils analogiques identiques. Mode jeu désactivé, éclairage fixe #248E1F à 100 % |
| Mouse Dock Chroma 007E | Lecture après les essais | Fixe #248E1F à 100 %, identique. Aucune écriture |
| DeathAdder V2 Pro 007D | Lecture avant les essais | 1 600 × 1 600 DPI, 1 000 Hz, fixe #248E1F à 100 %. Aucune écriture. Souris en veille à la relecture finale |

Le premier essai d’allocation a renvoyé « occupé » avant l’écriture. L’unique bloc créé, encore vierge, a été vérifié et libéré. Après adaptation des délais de lecture et du contrôle des blocs, le cycle complet d’installation et de restauration a réussi. Le nombre de macros et l’espace disponible ont retrouvé les valeurs de départ, zéro et 167 672 octets. Le compteur secondaire de recyclage est passé de 167 672 à 501 976 et peut dépasser la capacité totale. Aucune réinitialisation de la mémoire n’a été faite.

Le récepteur 007D a donné le même indicateur de couche dans les deux sens. RustSynapse conserve le mode lecture seule pour les affectations embarquées de cette connexion. Les boutons 4 et 5 et la molette sont configurables dans le mode Windows.

## Windows et interface

- Les cinq déclencheurs simulés ont produit les chaînes attendues dans la fenêtre de RustSynapse. F7 a renvoyé RSRS via une boucle, Maj + F7 a renvoyé HS, les deux boutons latéraux S4 et S5, le clic molette CM.
- Des événements Windows synthétiques envoyés à la fenêtre ont aussi déclenché les essais F7, Maj + F7 et clic molette. Les essais ne prouvent ni un appui physique ni l’exécution autonome sur ce clavier après fermeture. Aucun utilisateur n’était devant le PC.
- Dans la version installée, la capture locale a créé une chronologie F6, délai mesuré de 4 153 ms, clic molette. Une affectation temporaire au bouton 4 a été contrôlée dans le profil et l’aperçu. Ces modifications ont été abandonnées à la fermeture.
- Deux essais interactifs, hors suite automatique, ont vérifié l’exclusivité, l’installation et la libération des raccourcis et du gestionnaire des boutons Windows. Les essais temporaires n’ont enregistré aucune activation dans le profil.
- Les tests hors matériel couvrent notamment les brouillons, les menus, les liaisons, les conflits de raccourcis, la conversion AZERTY, les interruptions en cours de copie, les restaurations dans les deux ordres, l’import et les confirmations USB.

Les essais de cette version n’ont modifié ni les DPI ni l’éclairage. Les essais d’écriture RVB de la version précédente sont consignés dans [le relevé 0.4](essais-0.4.md).
