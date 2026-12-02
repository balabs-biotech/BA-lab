# CultureOps Next

Nouvelle application CultureOps, construite en parallèle de `batch-tracker/`.

> **Statut : socle initial — non connecté à la production, non destiné aux utilisateurs.**

## Objectif

Remplacer progressivement l'interface actuelle sans réécrire ni dupliquer le backend métier. L'application utilisera le projet Supabase existant, ses tables, ses politiques RLS, ses fonctions RPC et ses Edge Functions. L'ancienne interface restera disponible comme référence et solution de secours jusqu'à validation de la parité fonctionnelle.

## Principes non négociables

1. Une seule source de vérité pour les données : Supabase.
2. Les composants d'interface ne contiennent ni SQL ni règles métier.
3. Les règles de sécurité restent imposées côté serveur (RLS, RPC et Edge Functions).
4. Aucun secret Supabase, notamment une clé service-role/secret, ne doit être présent dans le navigateur.
5. Les cas d'utilisation sont isolés des composants React et testés indépendamment.
6. Chaque module doit pouvoir être réparé ou remplacé sans refondre les autres.
7. Navigation principale explicite ; la carte biologique reste une vue secondaire, jamais un passage obligatoire.
8. Accessibilité clavier/tactile, affichage RTL, français/arabe et respect de la préférence de mouvement réduit font partie de la qualité fonctionnelle.

## Démarrage local

Prérequis : Node.js `22.12+` ou une version LTS plus récente compatible avec Vite 8.

```bash
npm install
cp .env.example .env.local
npm run dev
```

Le socle actuel ne nécessite pas encore de credentials Supabase pour démarrer. Le raccordement réel viendra après la validation des contrats applicatifs et des droits.

## Commandes

- `npm run dev` : serveur de développement.
- `npm test` : tests unitaires du contrat de configuration publique.
- `npm run typecheck` : vérification TypeScript.
- `npm run build` : vérification TypeScript puis build Vite.
- `npm run validate` : tests et vérification TypeScript.

## Structure prévue

```text
src/
  app/              Composition de l'application et navigation
  modules/           Modules métier par secteur
  domain/            Modèles, invariants et règles métier pures
  application/       Cas d'utilisation et ports
  infrastructure/    Supabase et adaptateurs externes
  components/        Composants partagés, sans logique métier
  visualizations/    Graphes et vues scientifiques
  core/              Configuration, erreurs et primitives communes
```

Les dossiers fonctionnels seront créés au fur et à mesure de leur première implémentation testée ; les répertoires vides ne sont pas ajoutés artificiellement.

## Documentation

- [Plan d'action et suivi](./docs/PLAN-ACTION.md)
- [Architecture cible](./docs/ARCHITECTURE.md)
- [Registre de réutilisation](./docs/REUSE-REGISTER.md)
- [Inventaire fonctionnel de l'ancien moteur](./docs/FUNCTION-INVENTORY.md)
- [Prototype comparatif des trois directions](./prototypes/record-directions.html) — données fictives, sans accès Supabase
- [Notes de conception des trois directions](./docs/DESIGN-EXPLORATION.md)
- [Décision Rust / WebAssembly](./docs/RUST-DECISION.md)

## Important

La configuration GitHub Pages finale n'est pas modifiée dans cette première passe. Le build sera d'abord validé indépendamment ; l'intégration au déploiement existant devra préserver le site public BA Labs et ses URL.
