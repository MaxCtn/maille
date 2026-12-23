<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/marque/logo-white.svg">
    <img src="docs/marque/logo-primary.svg" alt="Maille" width="260">
  </picture>
</p>

<p align="center"><b>Combien il te reste jusqu'à la paie ? Tout reste sur ton ordinateur.</b></p>

<p align="center">
  <a href="https://maxctn.github.io/maille/">Essayer avec des données inventées</a>&emsp;
  <a href="#installer">Installer</a>&emsp;
  <a href="CONFIDENTIALITE.md">Ce qui sort de ton ordinateur</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/captures/mois-noir.webp">
  <img src="docs/captures/mois.webp" alt="L'écran Ce mois : il te reste 1 284 € et la paie arrive dans 5 jours, soit 256 € par jour. À côté, tes achats de chaque jour. En dessous, l'argent parti par catégorie et ce qui va tomber bientôt.">
</picture>

Le chiffre retire les prélèvements qui vont tomber, dit de quand il date, et se grise quand il est trop vieux.

Pour Mac, Windows et Linux. Gratuit, sans compte à créer, sans serveur, sans publicité, sans statistiques.

| Où part l'argent | Ce qui revient chaque mois |
|---|---|
| ![Écran Dépenses](docs/captures/depenses.webp) | ![Écran Abonnements](docs/captures/abonnements.webp) |
| **Tout au même endroit** | **Ton Claude, avec tes vrais chiffres** |
| ![Écran Comptes](docs/captures/comptes.webp) | ![Écran Assistant](docs/captures/assistant.webp) |

## Installer

| Ton ordinateur | Télécharge | Au premier lancement |
|---|---|---|
| Mac, macOS 13.3 ou plus récent | [Maille-mac.dmg](https://github.com/MaxCtn/maille/releases/latest/download/Maille-mac.dmg) | Glisse Maille dans Applications, puis ouvre-la. |
| Windows 10 ou 11 | [Maille-windows.exe](https://github.com/MaxCtn/maille/releases/latest/download/Maille-windows.exe) | « Informations complémentaires », puis « Exécuter quand même ». |
| Linux | [AppImage](https://github.com/MaxCtn/maille/releases/latest/download/Maille-linux.AppImage) ou [.deb](https://github.com/MaxCtn/maille/releases/latest/download/Maille-linux.deb) | `chmod +x Maille-linux.AppImage` |

Microsoft ne connaît pas encore Maille, d'où cette étape sur Windows, une seule fois. Windows et Linux sont tout neufs :
l'app y a passé ses tests automatiques, pas encore des mois d'usage.

### Vérifier le fichier

GitHub fabrique chaque fichier à partir du code de ce dépôt, et le signe. Avec [GitHub CLI](https://cli.github.com) :

```sh
gh attestation verify Maille-windows.exe --repo MaxCtn/maille
```

Sur Mac, la signature d'Apple s'ajoute ensuite. Retire-la d'une copie pour retrouver le programme de GitHub :

```sh
cp /Applications/Maille.app/Contents/MacOS/maille maille
codesign --remove-signature maille
gh attestation verify maille --repo MaxCtn/maille
```

## Mettre tes comptes

| | Marche avec | Il te faut |
|---|---|---|
| **Importer un fichier** | Toutes les banques | Un relevé CSV, OFX ou QIF, téléchargé sur le site de ta banque. 1 minute. |
| **Relier ta banque** | Les banques de la liste ci-dessous | Un accès gratuit chez Enable Banking, que l'app t'aide à créer en 5 minutes. Ensuite, un clic sur « Mettre à jour ». |
| **Noter à la main** | Livret, PEA, assurance-vie, liquide | Un nom et un solde. |

Un relevé importé deux fois, ou deux relevés qui se chevauchent, ne créent pas de doublon.

<details>
<summary><b>Banques à relier</b></summary>

BNP Paribas, Banque Populaire, BoursoBank, Caisse d'Épargne, CIC, Crédit Agricole, Crédit Mutuel, Fortuneo, Hello bank!, La
Banque Postale, LCL, Monabanq, N26, PayPal, Qonto, Revolut, Société Générale, Sumeria, Wise, et des banques d'autres pays
d'Europe.

La liste vient d'[Enable Banking](https://enablebanking.com), un service agréé auquel les banques ouvrent leurs comptes. Elles
n'ont pas toutes été essayées avec Maille : [dis-le](https://github.com/MaxCtn/maille/issues/new?template=banque.yml) si la
tienne bloque.

- Les banques n'ouvrent que les comptes de paiement. Livrets et placements se notent à la main.
- L'accord dure 180 jours pour la plupart des banques, puis se redonne en deux clics.
- Chacun crée son propre accès, à son nom, pour ses propres comptes. Maille ne partage aucune clé.

</details>

## Brancher ton Claude

Écran **Assistant**, « Ajouter Maille à Claude » : ton app Claude sait alors lire tes totaux, avec l'abonnement que tu as déjà.
Tu peux aussi discuter dans Maille, avec une clé API.

> Combien de mois je tiens avec mon épargne ? Où est-ce que je peux réduire de 100 € sans me priver ?

Claude reçoit des totaux par mois et par catégorie, jamais la liste de tes opérations, un nom de personne ou un numéro de
compte. L'écran montre le résumé qu'il lit, et la [page de confidentialité](CONFIDENTIALITE.md#ce-que-claude-reçoit) dit le
reste.

C'est une IA, elle peut se tromper. Elle aide à lire tes comptes, mais ne dit jamais quel titre acheter ou vendre, et ne
remplace ni un conseiller financier ni un fiscaliste.

## Et après

- **Plus de relevés compris du premier coup.** Si Maille te demande de choisir les colonnes, [donne-moi leur
  nom](https://github.com/MaxCtn/maille/issues/new?template=banque.yml), jamais le relevé.
- **Annuler un import**, et un guide « où cliquer » par banque.
- **Des alertes calculées sur ton ordinateur** : un abonnement qui augmente, un prélèvement qui ne passera pas.

Pas prévu : un serveur, une version payante, des virements, des conseils de placement.

## Développer

Il faut [Rust](https://rustup.rs) 1.100, [Node.js](https://nodejs.org) 26 et les
[bibliothèques de Tauri](https://tauri.app/start/prerequisites/).

```sh
npm install
npm run dev                                          # l'interface dans le navigateur, sur des données inventées
python3 fixtures/generer_donnees.py fixtures/racine  # des comptes inventés pour l'app
MAILLE_RACINE=$PWD/fixtures/racine npm run tauri dev # l'app sur ces comptes
cargo test --workspace
```

| Dossier | Quoi |
|---|---|
| `core/` | Le cœur en Rust : lecture des relevés, banques, base SQLite, classement, prévisions, assistant |
| `src-tauri/` | L'app ([Tauri 2](https://tauri.app)) et le serveur local que lit Claude (`--mcp`) |
| `src/` | L'interface en React |

N'écris jamais un test à partir d'un vrai relevé : invente les noms et les montants.

## Licence

Maille est à source disponible, sous licence [PolyForm Noncommercial 1.0.0](LICENSE) : usage, modification et partage libres,
hors usage commercial. Ce n'est pas de l'open source au sens de l'OSI.

Icônes [Papicons](https://github.com/PapillonApp/Papicons) (MIT, © 2025 Association Papillon), logos des marques
[Simple Icons](https://simpleicons.org) (CC0), police
[Gabarito](https://github.com/naipefoundry/gabarito) (OFL), chiffres animés [NumberFlow](https://number-flow.barvian.me) (MIT).
[Toutes les licences](LICENCES-TIERCES.txt).

Projet personnel et gratuit, sans support payant. Maille n'est lié ni à une banque, ni à Enable Banking, ni à Anthropic, ni
aux marques dont l'app montre le logo : chaque marque et chaque logo appartient à son propriétaire. Claude est une marque
d'Anthropic.

**In English:** Maille is a local-first budgeting app for people with French bank accounts, on macOS, Windows and Linux. The
interface is in French only. Source-available, noncommercial use.

<sub>Toutes les captures montrent des données inventées. Created by Nuvix.</sub>
