# Cartographie de maintenance CSS — site public BAL

## État observé sur la branche `feat/bal-official-logo-brand-refresh`

La page `ecosystem/index.html` charge 13 feuilles CSS dans cet ordre. Les 12 premières sont historiques ; `bal-brand-identity.css` est la couche de marque chargée en dernier.

| Ordre | Feuille | Taille observée | Responsabilité à préserver |
|---:|---|---:|---|
| 1 | `site-base.css` | 188,5 kB | Socle global, layout et styles de repli |
| 2 | `brand-system.css` | 210,4 kB | Styles historiques de marque et composants éditoriaux |
| 3 | `site-overrides.css` | 224,3 kB | Correctifs historiques de page et adaptations finales |
| 4 | `chapter-navigation.css` | 40,2 kB | Navigation et transitions entre chapitres |
| 5 | `reactbits-adaptations.css` | 9,0 kB | Adaptations d'interactions et de composants |
| 6 | `vengeance-adaptation.css` | 48,3 kB | Adaptations visuelles du système d'interface |
| 7 | `editorial-refinement.css` | 95,2 kB | Sections éditoriales, catalogue et univers |
| 8 | `chapter-atmosphere.css` | 11,4 kB | Ambiance et surfaces des chapitres |
| 9 | `visual-continuity.css` | 18,7 kB | Continuité visuelle entre sections |
| 10 | `chapter-repair.css` | 63,9 kB | Correctifs structurels et responsive des chapitres |
| 11 | `chromatic-direction.css` | 23,1 kB | Harmonisation chromatique historique |
| 12 | `desktop-home-refinement.css` | 29,4 kB | Ajustements de la page d'accueil desktop |
| 13 | `bal-brand-identity.css` | 31,0 kB | Tokens BAL, alias de compatibilité et couche de marque finale |

Les tailles sont des longueurs de contenu UTF-8 observées dans GitHub, arrondies ; elles ne représentent pas les tailles compressées servies au navigateur.

## Constat

- La cascade contient environ 993 kB de CSS source avant compression.
- `brand-system.css` et `site-overrides.css` sont les deux feuilles les plus volumineuses et présentent un grand nombre de déclarations `!important`.
- Plusieurs responsabilités éditoriales se recouvrent entre `site-base.css`, `brand-system.css`, `site-overrides.css`, `editorial-refinement.css`, `desktop-home-refinement.css` et `bal-brand-identity.css`.
- Les feuilles de navigation, de chapitres et d'adaptation peuvent piloter des composants générés dynamiquement ; l'absence d'un sélecteur dans le HTML statique ne prouve donc pas qu'il est inutilisé.
- L'ordre actuel de chargement participe au rendu. Supprimer ou réordonner une feuille sans test navigateur peut réintroduire des styles historiques ou casser les interactions.

## Propriété cible

| Domaine | Feuille propriétaire cible |
|---|---|
| Tokens de marque et alias temporaires | `bal-brand-identity.css` |
| Socle HTML, typographie de base, grille globale | `site-base.css` |
| Header, hero, sections éditoriales et catalogue | `editorial-refinement.css` (migration progressive depuis les autres feuilles) |
| Navigation et transitions de chapitres | `chapter-navigation.css` |
| Adaptations des composants interactifs | `reactbits-adaptations.css` et `vengeance-adaptation.css` jusqu'à preuve de migration |
| Responsive et correctifs des chapitres | `chapter-repair.css` jusqu'à migration vérifiée |
| Atmosphère et continuité | À fusionner dans les feuilles propriétaires après comparaison visuelle |
| Ajustements spécifiques au hero desktop | À migrer dans le bloc hero propriétaire avant suppression de la feuille dédiée |

## Ordre de consolidation recommandé

1. Établir des captures de référence desktop, tablette et mobile pour l'accueil, le catalogue, les huit univers, la méthode et l'explorateur 2D.
2. Extraire les règles actives par composant, en tenant compte des états dynamiques et des classes injectées par JavaScript.
3. Déplacer les règles vers une feuille propriétaire sans modifier simultanément leur contenu.
4. Comparer les captures et exécuter les tests de navigation, filtres, langue, clavier et explorateur.
5. Supprimer uniquement les règles dont l'équivalence visuelle et fonctionnelle est démontrée.
6. Réduire progressivement le nombre de feuilles chargées ; ne pas fusionner tous les fichiers en une seule opération.

## Garde-fous

- Ne pas supprimer une règle uniquement parce que son sélecteur n'apparaît pas dans `index.html`.
- Ne pas retirer les déclarations `!important` en masse : certaines compensent des styles hérités ou injectés.
- Ne pas modifier les scripts de navigation ou le moteur 2D dans le cadre de la consolidation CSS.
- Garder `bal-brand-identity.css` comme source de vérité des tokens `--bal-*`.
- Ne pas fusionner la PR tant que les workflows CI, storefront et explorateur ne sont pas terminés avec succès et que les contrôles visuels n'ont pas été réalisés.

## Limite de cet audit

Cette cartographie est un inventaire statique des feuilles chargées et de leur taille. Elle n'est pas une mesure de couverture CSS à l'exécution : aucun navigateur instrumenté ni coverage report n'a été exécuté dans cette passe.
