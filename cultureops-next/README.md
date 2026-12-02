# CultureOps Next

Nouvelle interface de CultureOps, développée indépendamment de `batch-tracker/`.

## Invariants

- L'application historique reste disponible et inchangée pendant la migration.
- Le projet Supabase existant reste la source de vérité : aucun second projet, schéma ou stockage métier parallèle.
- Le dossier `supabase/` reste réservé au backend (migrations, fonctions, configuration et tests SQL).
- Cette application est une sœur de `batch-tracker/` et de `supabase/`, pas un sous-dossier du backend.
- Aucune migration destructive ni écriture sur les données de production pendant les premières étapes.
- Les règles d'accès existantes (authentification, organisation active, RLS) sont conservées.

## Organisation cible

```text
cultureops-next/
├── docs/                 # décisions d'architecture et registre de migration
├── public/               # ressources statiques
└── src/
    ├── app/              # composition et démarrage
    ├── domain/           # modèles, invariants et règles métier pures
    ├── application/      # cas d'utilisation et ports
    ├── infrastructure/   # adaptateurs Supabase, stockage local et API
    ├── modules/          # mycology, green-tech, laboratory
    ├── components/       # composants d'interface partagés
    ├── visualizations/   # graphes et visualisations spécialisées
    └── test/             # tests unitaires et d'intégration
```

Les répertoires seront créés avec leur première implémentation, pas avec des fichiers vides.

## Documentation de référence

- [Architecture cible](docs/architecture.md)
- [Registre de récupération et migration](docs/migration-register.md)
- [Décision sur Rust](docs/rust-policy.md)

## État

Socle documentaire initial. Aucun écran de production, aucune connexion Supabase et aucun déploiement ne sont déclarés terminés à ce stade.
