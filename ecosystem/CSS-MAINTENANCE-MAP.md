# Cartographie de maintenance CSS — site public BAL

## État actuel observé sur la branche `main` — 24 décembre 2026

La page `ecosystem/index.html` charge **12 feuilles CSS**, dans l'ordre ci-dessous. Les tailles sont les longueurs de contenu UTF-8 retournées par GitHub ; elles ne représentent pas les octets réellement transférés après compression.

| Ordre | Feuille | Taille observée | Responsabilité à préserver |
|---:|---|---:|---|
| 1 | `site-base.css` | 188,5 kB | Socle global, layout et styles de repli |
| 2 | `brand-system.css` | 210,5 kB | Styles historiques de marque et composants éditoriaux |
| 3 | `site-overrides.css` | 224,4 kB | Correctifs historiques de page et adaptations finales |
| 4 | `chapter-navigation.css` | 40,2 kB | Navigation et transitions entre chapitres |
| 5 | `reactbits-adaptations.css` | 9,0 kB | Adaptations d'interactions et de composants |
| 6 | `vengeance-adaptation.css` | 48,3 kB | Adaptations visuelles du système d'interface |
| 7 | `editorial-refinement.css` | 95,3 kB | Sections éditoriales, catalogue et univers |
| 8 | `chapter-atmosphere.css` | 11,4 kB | Ambiance et surfaces des chapitres |
| 9 | `visual-continuity.css` | 18,7 kB | Continuité visuelle entre sections |
| 10 | `chapter-repair.css` | 64,0 kB | Correctifs structurels et responsive des chapitres |
| 11 | `desktop-home-refinement.css` | 29,4 kB | Ajustements de la page d'accueil desktop |
| 12 | `bal-brand-identity.css` | 52,7 kB | Tokens BAL, alias de compatibilité, identité et correctifs finaux |

**Total de la cascade de l'écosystème : 992,5 kB de CSS source.** La feuille `chromatic-direction.css` figurant dans l'ancien inventaire n'est plus chargée et n'est pas incluse dans ce total.

## Constat actuel

- `brand-system.css` et `site-overrides.css` restent les deux feuilles les plus volumineuses et les plus denses en déclarations `!important`.
- Plusieurs responsabilités éditoriales se recouvrent entre `site-base.css`, `brand-system.css`, `site-overrides.css`, `editorial-refinement.css`, `desktop-home-refinement.css` et `bal-brand-identity.css`.
- Les feuilles de navigation, de chapitres et d'adaptation peuvent piloter des composants générés dynamiquement ; l'absence d'un sélecteur dans le HTML statique ne prouve donc pas qu'il est inutilisé.
- L'ordre actuel de chargement participe au rendu. Supprimer ou réordonner une feuille sans test navigateur peut réintroduire des styles historiques ou casser les interactions.
- Aucun `@import` CSS n'a été détecté dans les feuilles contrôlées.

## Isolation de la boutique

- `store/index.html` ne charge plus `ecosystem/brand-system.css` : cette feuille de 210,5 kB était une dépendance inutile pour la boutique.
- Les tokens nécessaires à la boutique sont maintenant définis localement dans `store/store.css`. La boutique conserve ses propres feuilles `store.css` et `modern-web.css`.
- Il s'agit d'une réduction du CSS source déclaré et du graphe de ressources bloquantes ; le gain exact en octets transférés doit être mesuré dans le navigateur après compression.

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


## Résultats de l'audit statique approfondi — 20 décembre 2026

Analyse des cinq feuilles suivantes : `brand-system.css`, `site-overrides.css`, `bal-brand-identity.css`, `editorial-refinement.css` et `desktop-home-refinement.css`.

| Feuille | Règles CSS analysées | Sélecteurs distincts | Sélecteurs répétés dans la feuille |
|---|---:|---:|---:|
| `brand-system.css` | 992 | 441 | 239 |
| `site-overrides.css` | 1 871 | 605 | 468 |
| `bal-brand-identity.css` | 172 | 119 | 32 |
| `editorial-refinement.css` | 484 | 379 | 79 |
| `desktop-home-refinement.css` | 117 | 97 | 14 |

Les répétitions de sélecteurs ne sont pas en elles-mêmes des doublons : elles peuvent correspondre à des breakpoints, états ou variantes de composants différents. La comparaison stricte des règles (sélecteur et ensemble de déclarations normalisées) n'a révélé aucun doublon exact entre ces cinq feuilles.

### Pression de cascade sur les deux feuilles historiques principales

| Feuille | Déclarations `!important` | Blocs `@media` |
|---|---:|---:|
| `brand-system.css` | 3 511 | 68 |
| `site-overrides.css` | 2 904 | 132 |

Ces volumes indiquent une forte dépendance à la cascade et aux exceptions. Ils ne prouvent pas qu'une déclaration donnée est inutile.

### Recouvrements de sélecteurs exacts observés

- `bal-brand-identity.css` partage 6 sélecteurs exacts avec les deux grandes feuilles historiques : `html`, `body`, les éléments de navigation et la barre de défilement de navigation. Le nombre de règles concernées est de 11, car certains sélecteurs apparaissent dans plusieurs contextes.
- `editorial-refinement.css` partage 4 sélecteurs exacts avec les deux feuilles historiques : navigation, photo de mise en avant et image visuelle du catalogue (7 règles concernées).
- `desktop-home-refinement.css` ne partage aucun sélecteur exact avec ces deux feuilles historiques dans cette comparaison.

Ce constat ne mesure pas les recouvrements sémantiques : deux sélecteurs différents peuvent cibler le même composant, et un sélecteur partagé peut avoir des déclarations complémentaires.

### Décision de maintenance

Aucune règle n'a été supprimée ou déplacée à la suite de cet audit. Le coût de régression potentiel est trop élevé sans captures navigateur de référence, coverage CSS à l'exécution et tests des états pilotés par JavaScript.

La prochaine migration doit se faire composant par composant, en commençant par un périmètre isolable (par exemple le header et la navigation), avec :
1. capture de référence desktop et mobile ;
2. relevé des règles candidates et de leur ordre de cascade ;
3. déplacement à contenu constant ;
4. comparaison visuelle et tests clavier/langue/navigation ;
5. suppression de l'ancienne règle uniquement après validation.

**Statut : audit statique approfondi effectué ; consolidation destructive non autorisée à ce stade.**
