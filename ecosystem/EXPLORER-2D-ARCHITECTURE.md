# BA Labs — architecture de l’explorateur public Notion 2D

## Objectif

L’explorateur public représente la base de connaissances Notion comme un organisme mycélien continu. Il doit restituer les vraies pages et sous-pages, sans inventer de catégories ni perdre les relations documentaires.

Le centre est **la page MYCOLOGIE de Notion**. BA Labs reste l’identité du site, mais ne devient pas un nœud concurrent au centre du graphe.

## Référence du moteur

Le moteur 2D de l’Académie est la référence de géométrie et de rendu.

- Géométrie partagée : `ecosystem-core/explorer-2d-network.js`.
- Renderer Pixi partagé : `ecosystem-core/explorer-2d-pixi.js`.
- Adaptateur de données du site public : `ecosystem/explorer-2d-graph.js`.
- Adaptateur de rendu public : `ecosystem/explorer-2d-pixi.js`.
- Chargement des manifestes et navigation : `ecosystem/explorer-2d.js`.

Le site public réutilise donc le moteur de l’Académie au lieu de conserver un deuxième moteur graphique divergent. L’adaptateur public ne définit que la topologie Notion, les couleurs des huit univers, les épaisseurs de filaments et les règles d’affichage global. Le code de l’application Académie et celui de Culture Ops ne sont pas modifiés.

## Topologie documentaire

### Centre mycologique

Le centre graphique correspond à la page Notion MYCOLOGIE, avec son véritable identifiant et son URL canonique. Il possède trois sous-pages directes :

1. Ressources fongiques
2. Culture & multiplication
3. Applications mycologiques

Ces pages sont de vrais nœuds navigables, pas de simples libellés visuels.

La branche « Ressources fongiques » est elle-même développée selon Notion :
- « Pleurotes et ressources associées » : 13 fiches enfants.
- « Autres champignons » : 10 fiches enfants.
- « Champignons associés aux racines » : deux familles mycorhiziennes, avec leurs 8 et 4 fiches respectives.
- « Mycorhizes et interactions plante–champignon » : page de synthèse.

La structure localisée est conservée : les identifiants et titres de chaque langue sont distincts, tandis que les identifiants internes du graphe restent stables lorsque les pages sont des traductions. Les pages qui existent déjà dans un univers complémentaire sont dédupliquées par identifiant Notion ; leur lien transversal est conservé au lieu de créer un second nœud.

Le manifeste représente ainsi 45 pages canoniques dans la branche mycologique, centre compris, sans compter les pages déjà présentes dans les huit univers.

### Huit univers scientifiques

Les huit univers restent exactement dans cet ordre :

1. `microbiology`
2. `plants`
3. `ecology`
4. `bioprocesses`
5. `biomaterials`
6. `instrumentation`
7. `digital`
8. `physical`

Ils conservent leurs propres racines et leurs propres sous-arborescences. Dans Notion, ces pages sont sœurs de la page MYCOLOGIE sous la page d’exploration : elles ne doivent donc pas être artificiellement enregistrées comme ses enfants. Le lien entre le centre mycologique et chaque univers est un filament biologique de premier niveau, distinct d’une relation parent-enfant Notion.

### Pages, sous-pages et références

- Les manifestes FR / EN / AR / PT contiennent la page MYCOLOGIE, ses sous-pages directes et les huit arbres documentaires.
- Chaque page possède un identifiant Notion canonique et une URL `https://app.notion.com/p/{id}`.
- Un même identifiant Notion ne doit avoir qu’un seul nœud spatial.
- Les blocs de référence et liens internes deviennent des relations vers la page canonique, pas des copies de cette page.
- Les relations transversales sont conservées uniquement lorsqu’elles sont documentées dans Notion.
- Aucun lien de proximité ou anastomose synthétique ne doit être présenté comme une relation documentaire.

## Géométrie et hiérarchie des connexions

Le site reprend le champ d’ancres asymétriques de l’Académie, et non un anneau régulier de huit points.

La hiérarchie visuelle des connexions est explicite :

| Connexion | Épaisseur cible |
|---|---:|
| MYCOLOGIE → univers | 5,2 |
| Racine d’univers → première page | 3,2 |
| Génération suivante | 2,048 |
| Génération suivante | 1,311 |
| Générations profondes | décroissance jusqu’au minimum lisible |

Les connexions documentaires transversales restent plus fines que les ramifications hiérarchiques. Les territoires restent autonomes, sans secteurs rigides ni faux liens de parenté.

## Rendu et navigation

- Le renderer partagé de l’Académie assure les filaments, les jonctions, les nœuds et les labels.
- L’adaptateur public applique la palette BA Labs et les épaisseurs propres à la hiérarchie Notion.
- La vue globale montre le centre, les huit univers et les premières ramifications ; les générations profondes apparaissent progressivement au zoom.
- Les labels doivent rester lisibles et ne pas se chevaucher, sur desktop comme sur mobile.
- La sélection d’une page affiche son chemin documentaire et ses enfants directs.
- L’ouverture de Notion reste une action explicite ; sélectionner un nœud ne quitte pas l’explorateur.
- Les quatre langues, le RTL arabe, le tactile et la navigation clavier sont conservés.

## Critères de validation

1. La page MYCOLOGIE est le centre géométrique et documentaire.
2. Ses trois sous-pages directes sont présentes et ouvrent chacune leur propre page Notion.
3. Les huit univers sont présents, autonomes et dans le bon ordre.
4. Chaque page Notion canonique n’apparaît qu’une seule fois.
5. Les liens transversaux sont documentés et traçables.
6. Le site utilise la géométrie et le renderer partagés de l’Académie.
7. L’épaisseur exprime clairement la filiation des générations.
8. Desktop, mobile, FR / EN / AR / PT, RTL et accessibilité passent les tests.
9. Aucun déploiement public n’intervient avant validation de la PR et inspection visuelle.

## État du chantier

La mise à jour est en cours sur la branche `rework/public-academy-notion-bridge-20261214`, PR #442. La branche n’est pas fusionnée et aucun changement n’est publié sur GitHub Pages.
