# CLAUDE.md

Les règles techniques du projet (architecture, commandes, validation, revue de
code) sont dans `AGENTS.md` et s'appliquent intégralement :

@AGENTS.md

## Contexte du fork

- Ce dépôt est un **fork personnel** de Wealthfolio : `RubanTome/wealthfolio`
  (remote `origin`).
- Le projet original (`afadil/wealthfolio`) est l'upstream. **Ne jamais ouvrir
  de pull request, d'issue ni pousser quoi que ce soit vers le dépôt original.**
- Objectif : adapter Wealthfolio à mon usage en ajoutant, retirant et modifiant
  certaines fonctionnalités. La liste sera précisée au fil des demandes (voir «
  Fonctionnalités prévues » ci-dessous).

## Workflow Git

- `main` est la branche d'intégration : c'est là que tout est fusionné et qu'on
  retrouve la version complète dont j'ai besoin.
- **Ne jamais développer directement sur `main`.** Pour chaque fonctionnalité
  demandée, créer une branche dédiée depuis un `main` à jour. Seule exception :
  le fichier `CLAUDE.md` lui-même peut être commité sur `main`.
- **Une branche par fonctionnalité**, avec un nom court qui décrit la
  fonctionnalité (ex. ajout d'un graphe → branche `graphe`).
- Quand la fonctionnalité est prête et validée par moi, elle est fusionnée dans
  `main` (via une PR sur mon fork).
- Messages de commit au format Conventional Commits, comme l'historique existant
  (`feat(scope): ...`, `fix(scope): ...`).
- Les pull requests ciblent **uniquement `main` de mon fork**. Toujours préciser
  le dépôt et la base explicitement, car `gh` peut proposer l'upstream par
  défaut sur un fork :

  ```sh
  gh pr create --repo RubanTome/wealthfolio --base main --head <branche>
  ```

- Vérifier avant chaque `gh pr create` / `gh pr ...` que la cible est bien
  `RubanTome/wealthfolio`. En cas de doute, demander.
- Ne pas fusionner (merge) les PR moi-même sans accord explicite.

## Équipe d'agents

**Au début de chaque session, lis `.claude/team/memoire/chef.md`** (carnet du
chef : décisions, état des fonctionnalités, prochaine étape) et mets-le à jour
avant de terminer une étape importante. C'est la seule continuité entre les
sessions : une nouvelle session ne voit pas les conversations précédentes.

La session principale joue le rôle de **chef de projet**. Elle ne code pas
elle-même une fonctionnalité : elle planifie, délègue, relit et tranche. Les
sous-agents sont définis dans `.claude/agents/` :

| Agent      | Modèle | Rôle                                                                         |
| ---------- | ------ | ---------------------------------------------------------------------------- |
| `backend`  | Opus   | Rust : crates, serveur Axum, commandes Tauri ; rédige le contrat d'interface |
| `frontend` | Opus   | React/TypeScript : pages, adapters, traductions ; consomme le contrat        |
| `testeur`  | Sonnet | Compile, lance les tests, déploie en local, teste dans le navigateur         |
| `git`      | Sonnet | Seul à écrire dans Git : branches, commits, push, pull requests              |

Le chef de projet tourne avec le modèle de la session (Opus de préférence).

Un sous-agent ne peut pas lancer d'autres sous-agents : c'est donc le chef de
projet qui les lance tous, et le back-end et le front-end se coordonnent par le
contrat d'interface, le chef relayant ce qui doit l'être.

### Où vivent les fichiers de l'équipe

- **La racine du dépôt est le QG** : elle reste en permanence sur la branche
  `equipe-agents`, c'est là que tourne la session du chef de projet et que les
  agents sont chargés. On n'y change jamais de branche.
- **Chaque fonctionnalité a son worktree** `wt/<branche>/` (exclu de Git via
  `.git/info/exclude`), créé par l'agent `git` depuis `main`. Les agents y
  travaillent ; la branche ne contient que le code de la fonctionnalité.
- Compilation Rust partagée par tous les worktrees :
  `CARGO_TARGET_DIR=%LOCALAPPDATA%\wealthfolio-target` (hors OneDrive).

- `.claude/agents/` et cette section sont versionnés **uniquement sur la branche
  `equipe-agents`**, jamais fusionnée dans `main` (qui ne contient que le
  programme fini).
- `.claude/team/` est local, exclu de Git via `.git/info/exclude` : il reste en
  place quand on change de branche. Il contient `memoire/<agent>.md` (ce que
  chaque agent a appris, relu au début de chaque tâche), `<branche>/contrat.md`
  et `outils/` (lanceur de l'aperçu web local).

### Déroulé d'une fonctionnalité

1. **Cadrage** : le chef reformule la demande, pose les questions qui changent
   le périmètre, puis découpe en tâches back-end, front-end, test et Git, avec
   la note **Architecture impact**. L'utilisateur valide le plan.
2. **Branche** : l'agent `git` crée la branche et son worktree `wt/<branche>/`
   depuis `main` à jour, et y installe les dépendances.
3. **Contrat** : le chef crée `.claude/team/<branche>/contrat.md` (non
   versionné) avec les sections « Commandes », « Types », « Codes d'erreur », «
   Comportement », « Questions du front-end », « Changements ». L'agent
   `backend` le remplit en premier.
4. **Développement, l'un après l'autre par défaut** : `backend` d'abord, puis
   `frontend` sur le contrat rempli. Pour une grosse fonctionnalité dont le
   contrat est stable, le chef peut les lancer en parallèle (en arrière-plan),
   chacun sur son périmètre de fichiers. Le chef relance l'agent déjà lancé
   (SendMessage) plutôt que d'en démarrer un nouveau : il garde son contexte.
5. **Revue par le chef** : il lit chaque diff selon les « Code review rules »
   d'`AGENTS.md`, vérifie que le rapport correspond au code réel (une commande
   annoncée « passée » doit avoir été lancée), et renvoie les corrections à
   l'agent responsable. Il ne corrige pas lui-même le code d'un agent.
6. **Test** : l'agent `testeur` valide l'ensemble et rend un rapport de bugs ;
   chaque bug repart chez `backend` ou `frontend`, puis repasse au testeur.
7. **Commit** : l'agent `git` commite sur la branche quand le chef a validé le
   rapport du testeur.
8. **Pull request** : seulement après accord explicite de l'utilisateur, l'agent
   `git` pousse la branche et ouvre la PR vers `main` du fork. La fusion reste
   une décision de l'utilisateur.

### Règles d'encadrement

- Le chef donne à chaque agent un brief complet (worktree, fichiers concernés,
  contrat, critère de fin) : un sous-agent démarre sans le contexte de la
  conversation.
- Deux agents n'écrivent jamais dans les mêmes fichiers en même temps.
- Un rapport d'agent n'est pas une preuve : le chef vérifie le diff et les
  résultats avant de rapporter quoi que ce soit à l'utilisateur.
- Une tâche courte (une question, une petite correction) n'a pas besoin de toute
  l'équipe : le chef la fait directement ou avec un seul agent.

### Plus tard : conteneur de recette

Un conteneur Docker sur le serveur personnel de l'utilisateur, accessible au
`testeur`, servira à déployer et tester l'application en conditions réelles. Pas
encore configuré.

## Fonctionnalités prévues

L'état à jour des fonctionnalités est tenu dans le carnet du chef
(`.claude/team/memoire/chef.md`).
