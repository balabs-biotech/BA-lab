# Synchronisation — modèle d'exécution du transport

**Statut :** frontière asynchrone implémentée et validée par le workflow Rust Core ; adaptateurs réseau et contrat wire restent à définir.  
**Périmètre :** CultureOps Next, branche `cultureops-next/rust-first`.  
**Effet :** changement de l'API Rust du port et des fonctions de dispatch ; aucun client HTTP, codec JSON ou backend n'est ajouté.

## Constat vérifié

Le runtime expose désormais un port asynchrone :

```rust
#[allow(async_fn_in_trait)]
pub trait SyncTransportPort {
    type Error;

    async fn send(
        &self,
        envelope: &SyncTransportEnvelope,
    ) -> Result<SyncServerResponse, Self::Error>;
}
```

`send_validated_envelope`, `send_validated_envelope_with_clock`, `dispatch_claimed_delivery`, `dispatch_claimed_delivery_with_clock` et `run_one_sync_worker_invocation` propagent l'attente asynchrone. Les tests unitaires utilisent un exécuteur minimal réservé à `cfg(test)` ; le runtime de production n'introduit aucun exécuteur.

Le workspace cible Rust 1.77. Les plateformes décidées pour CultureOps Next sont Android natif et Web navigateur. Le port est générique (dispatch statique) et le runtime ne dépend actuellement d'aucun exécuteur asynchrone ni client HTTP.

## Problème résolu et limite restante

L'ancienne interface synchrone ne convenait pas à Fetch côté navigateur. Cette incompatibilité est résolue par le port asynchrone : chaque plateforme peut maintenant attendre son propre transport sans bloquer le runtime partagé.

La frontière wire reste toutefois absente : aucune route, méthode HTTP, convention d'en-têtes, représentation JSON, encodage des octets canoniques ou correspondance normative entre statuts HTTP et `SyncServerResponse` n'est approuvée. Aucun adaptateur réseau réel ne doit être présenté comme compatible avant cette décision.

## Décision technique mise en œuvre

Le port de transport et la chaîne de dispatch ont été convertis en modèle asynchrone, sans introduire d'exécuteur dans les crates métier ou dans le runtime commun.

Forme implémentée :

```rust
pub trait SyncTransportPort {
    type Error;

    async fn send(
        &self,
        envelope: &SyncTransportEnvelope,
    ) -> Result<SyncServerResponse, Self::Error>;
}
```

Les fonctions de dispatch et le worker one-shot sont eux aussi asynchrones et attendent ce port. Le runtime reste générique sur l'implémentation concrète ; aucun objet `dyn SyncTransportPort` n'est requis par l'architecture actuelle.

### Contraintes de conception

1. **Pas d'exécuteur commun.** Android et Web pilotent l'exécution depuis leurs runtimes de plateforme. Le crate runtime ne choisit ni Tokio, ni async-std, ni un exécuteur navigateur.
2. **Pas de contrainte `Send` dans le contrat commun par défaut.** Les futures issues d'API navigateur peuvent être non-`Send`. Un adaptateur natif qui a besoin d'une tâche `Send` peut imposer cette contrainte à sa propre frontière, sans l'imposer au contrat partagé.
3. **Pas de changement de responsabilité.** Le transport effectue l'échange authentifié et la traduction wire stricte. Le runtime conserve validation d'enveloppe, contrôle de lease, validation du reçu et persistance locale.
4. **Timeout et annulation conservateurs.** Un timeout, une annulation après dispatch ou une perte de réponse restent un résultat inconnu. L'opération garde le même identifiant, les mêmes octets canoniques et le même digest ; aucune réponse inconnue ne devient un acquittement.
5. **Lease toujours bornée.** La durée maximale du bail doit couvrir le délai de requête et la marge de persistance. Une réponse qui revient après expiration ne peut pas acquitter localement, même si le serveur a réussi.
6. **Pas de dépendance HTTP dans le runtime.** Les adaptateurs peuvent utiliser des clients différents. Le choix concret (Fetch côté navigateur, client natif côté Android) intervient après le contrat wire.
7. **Pas de dépendance de sérialisation dans Core.** Les DTO wire et leurs codecs restent hors du domaine métier. Le format JSON, les champs et les statuts ne sont pas définis par cette décision.

## Alternatives écartées

| Option | Motif |
|---|---|
| Garder `send()` synchrone et bloquer le navigateur | Incompatible avec le modèle Fetch ; risque de blocage du thread UI |
| Introduire un client HTTP bloquant dans le runtime commun | Couple le runtime à une implémentation et ne résout pas la cible Web |
| Ajouter immédiatement Tokio ou un exécuteur au runtime | Déplace une décision de plateforme dans une crate commune et ajoute une dépendance non nécessaire au contrat |
| Ajouter maintenant un adaptateur HTTP avec des champs JSON supposés | Le contrat wire et le mapping des réponses ne sont pas approuvés ; risque de fausse compatibilité |

## Migration restante après la conversion asynchrone

1. **Terminé :** convertir `SyncTransportPort`, les fonctions de dispatch et le worker one-shot en fonctions asynchrones, sans modifier l'ordre read → claim commit → network → outcome commit.
2. **Terminé :** adapter les tests unitaires et SQLite ; un transport de test suspend sa future une fois et conserve un état `Rc` non-`Send` à travers l'attente, démontrant que le runtime n'impose pas `Send` aux futures de plateforme.
3. **À faire :** ajouter des tests de timeout/annulation et de réponse tardive : résultat inconnu, aucune persistance de succès, récupération par la même identité d'opération.
4. **Validé :** le workflow CI général installe Rust 1.77.0 et exécute `cargo test --workspace`, `cargo fmt --all -- --check` et `cargo clippy --workspace --all-targets -- -D warnings`. Le run `48228498014` sur le commit `9f8bf464fb4304ec98b9451ef58034d61823d97d` a réussi.
5. **À faire :** définir et approuver le codec wire versionné, puis implémenter les adaptateurs HTTP natifs/navigateur sur ce contrat.

## Validation de la conversion asynchrone

- Commit `ebd7cb41f5589ab5e41768f238b0a3d97c1ac08a` : workflows **CultureOps Rust Core** et **CI** généraux réussis ; les deux runs se sont terminés avec succès.
- Le workflow **CultureOps Rust Core** run `48227287411` est également terminé avec succès : formatage, frontières de dépendances, tests du workspace et Clippy réussis.
- Le test SQLite de dispatch traverse un transport asynchrone qui suspend une fois avant de retourner sa réponse. Le future transporte un `Rc`, donc n'est pas `Send` ; la validation confirme que le runtime partagé n'impose pas cette contrainte.
- Le workflow **CultureOps Rust Core** dédié utilise `stable` ; la validation MSRV est assurée séparément par le job `cultureops-rust` du workflow **CI** général, qui installe explicitement Rust `1.77.0`.
- Run CI général `48228498014` sur `9f8bf464fb4304ec98b9451ef58034d61823d97d` : job `cultureops-rust` réussi sous Rust 1.77.0 (tests workspace, formatage et Clippy). La compatibilité MSRV du workspace est donc vérifiée pour ce commit.

## Critères d'acceptation

- Le runtime partagé compile sans dépendance à un exécuteur ni à un client HTTP.
- Le transport asynchrone est attendu avant toute tentative de persistance d'outcome.
- Les invariants de scope, opération, digest, capacités et lease restent inchangés.
- Un timeout ou une annulation ne peut jamais être assimilé à `Applied` ou `AlreadyApplied`.
- Le stockage local ne dépend pas de la représentation JSON ou HTTP.
- Les adaptateurs Android et Web peuvent fournir des implémentations distinctes du même port.

## Incidence sur la progression

La conversion asynchrone est livrée, mais ne clôt pas le jalon transport : le transport HTTP concret, le serveur idempotent et les intégrations Android/Web restent non livrés. Les scores ne changent donc pas : worker interne **87,0 %**, synchronisation officielle **50,0 %** et global pondéré **48,72 %**.
