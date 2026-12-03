# Décisions d'architecture — CultureOps Next

Statut : décisions de fond adoptées ; choix d'hébergement et de synchronisation encore ouverts.

## ADR-001 — Rust est le noyau métier canonique

**Décision**

Les règles métier déterministes appartiennent aux crates Rust de CultureOps. Les interfaces et les services ne réimplémentent pas les invariants.

**Conséquences**

- Le noyau ne dépend pas du DOM, d'un framework UI, d'un SDK Supabase, d'un réseau ou d'un système de fichiers.
- Les entrées externes sont validées et converties en types de domaine aux frontières.
- Les erreurs du domaine sont typées ; chaque adaptateur décide comment les présenter ou les transporter.
- Les règles métier sont testées en Rust avant la construction des écrans qui les utilisent.

## ADR-002 — Ne pas choisir prématurément le mode d'exécution Rust

Le crate commence comme bibliothèque Rust pure, testable nativement. Le choix entre compilation WebAssembly, intégration native mobile, service serveur ou combinaison de ces modes sera pris après avoir figé les plateformes cibles et les contraintes de fonctionnement hors ligne.

Aucun framework d'interface ni runtime n'est imposé par le noyau.

## ADR-003 — Séparer vérité métier, cache local et archives

- Le projet Supabase existant reste le backend partagé pour l'identité, les organisations, les permissions et les données synchronisées.
- Le stockage local sur l'appareil est une capacité à concevoir pour le cache et le travail hors ligne ; il ne devient pas une seconde vérité concurrente.
- La synchronisation devra expliciter l'identité des opérations, l'idempotence, les conflits, les reprises et la suppression.
- Notion peut servir de couche documentaire ou d'archive d'historiques destinés à être consultés, mais ne doit pas devenir une base transactionnelle ni remplacer les données structurées.
- Aucun de ces flux n'est activé avant une décision dédiée sur les données conservées, leur durée de vie et les règles de synchronisation.

## ADR-004 — Autorisation et isolation organisationnelle

Le noyau Rust valide la cohérence métier ; il ne remplace pas l'autorisation serveur. Supabase Auth et RLS restent responsables de l'accès aux données partagées. Un identifiant d'organisation fourni par l'interface n'est jamais une preuve d'autorisation.

Le contrat `ApplicationContext` transporte trois identifiants opaques validés : utilisateur, organisation active et requête. Il sert à contextualiser et corréler un appel applicatif. Il doit être construit à partir d'une identité vérifiée par l'adaptateur ; sa présence ne prouve ni l'appartenance à l'organisation ni les permissions. Le noyau ne réalise aucune vérification d'accès et ne fait confiance à aucun identifiant d'organisation fourni directement par l'interface.

## Frontières métier prévues

Ces frontières sont des modules logiques, pas une obligation de créer immédiatement une crate par module.

1. **Identity context** — utilisateur, organisation active et capacités exposées par l'adaptateur.
2. **Biological materials** — espèces, souches, matériels, états et générations.
3. **Cultures and lineage** — cultures, relations parent/enfant, provenance et transferts.
4. **Production** — lots, étapes, entrées, sorties et contrôles qualité.
5. **Experiments** — expériences, unités expérimentales, traitements, répétitions et protocoles.
6. **Scientific records** — événements, observations, mesures, variables et unités.
7. **Operations** — tâches, stocks, maintenance et suivi opérationnel.
8. **Interchange** — validation, import/export, BAL-JSON et synchronisation.

## Ordre de construction

1. Types fondamentaux et invariants du domaine.
2. Relations biologiques et traçabilité.
3. Expériences, protocoles et enregistrements scientifiques.
4. Contrats d'application indépendants du stockage.
5. Adaptateurs Supabase et stockage local avec tests de frontière.
6. Intégration du noyau au runtime choisi.
7. Interface construite autour des cas d'utilisation réels.
8. Tests d'intégration, sécurité, synchronisation et parcours utilisateurs.

Un module n'est pas terminé parce que ses types compilent : il doit avoir ses invariants, ses tests, ses erreurs et des contrats documentés.
