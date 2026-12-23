//! Le vrai programme en serveur MCP (`--mcp`), sur les données factices du dépôt : ce qu'en voit le Claude de la personne.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use chrono::{NaiveDate, TimeDelta};
use serde_json::{Value, json};

/// La plus récente : plus d'échange d'ouverture, chaque demande dit qui la fait.
const RECENTE: &str = "2026-07-28";

struct Serveur {
    enfant: Child,
    entree: Option<ChildStdin>,
    lignes: Receiver<String>,
    version: &'static str,
    numero: u64,
    /// Tout ce que le serveur a écrit.
    ecrit: String,
}

impl Serveur {
    /// Lance le programme et ouvre la conversation, à la façon de la version `version` du protocole. Renvoie aussi la
    /// présentation du serveur.
    fn ouvrir(racine: &Path, version: &'static str) -> (Self, Value) {
        let mut enfant = Command::new(env!("CARGO_BIN_EXE_maille"))
            .arg("--mcp")
            .env("MAILLE_RACINE", racine)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let sortie = BufReader::new(enfant.stdout.take().unwrap());
        let (envoi, lignes) = channel();
        std::thread::spawn(move || sortie.lines().map_while(Result::ok).all(|l| envoi.send(l).is_ok()));
        let mut s = Self { entree: enfant.stdin.take(), enfant, lignes, version, numero: 0, ecrit: String::new() };
        let presentation = if version == RECENTE {
            let r = s.demander("server/discover", json!({}));
            assert!(r["supportedVersions"].as_array().unwrap().contains(&json!(RECENTE)), "{r}");
            r
        } else {
            let client = json!({"name": "essai", "version": "1"});
            let r = s.demander("initialize", json!({"protocolVersion": version, "capabilities": {}, "clientInfo": client}));
            assert_eq!(r["protocolVersion"], version);
            s.ecrire(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
            r
        };
        (s, presentation)
    }

    fn ecrire(&mut self, message: &Value) {
        writeln!(self.entree.as_mut().unwrap(), "{message}").unwrap();
    }

    /// Envoie une demande et attend sa réponse, entière.
    fn repondre(&mut self, methode: &str, mut params: Value) -> Value {
        if self.version == RECENTE {
            params["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion": RECENTE,
                "io.modelcontextprotocol/clientInfo": {"name": "essai", "version": "1"},
                "io.modelcontextprotocol/clientCapabilities": {},
            });
        }
        self.numero += 1;
        self.ecrire(&json!({"jsonrpc": "2.0", "id": self.numero, "method": methode, "params": params}));
        let ligne = self.lignes.recv_timeout(Duration::from_secs(60)).expect("pas de réponse");
        self.ecrit += &ligne;
        let v: Value = serde_json::from_str(&ligne).unwrap_or_else(|_| panic!("autre chose que du JSON : {ligne}"));
        assert_eq!((&v["jsonrpc"], &v["id"]), (&json!("2.0"), &json!(self.numero)), "{ligne}");
        v
    }

    fn demander(&mut self, methode: &str, params: Value) -> Value {
        let v = self.repondre(methode, params);
        assert!(v.get("error").is_none(), "{v}");
        v["result"].clone()
    }

    /// Texte rendu par un outil, et si c'est une erreur.
    fn outil(&mut self, nom: &str, arguments: Value) -> (String, bool) {
        let r = self.demander("tools/call", json!({"name": nom, "arguments": arguments}));
        (r["content"][0]["text"].as_str().unwrap().to_string(), r["isError"] == true)
    }

    /// Claude ferme la connexion : le programme s'arrête de lui-même, sans rien écrire d'autre.
    fn fermer(mut self) -> String {
        drop(self.entree.take());
        let fin = Instant::now() + Duration::from_secs(20);
        let statut = loop {
            match self.enfant.try_wait().unwrap() {
                Some(s) => break s,
                None if Instant::now() > fin => panic!("le serveur ne s'arrête pas"),
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        assert!(statut.success(), "{statut}");
        assert_eq!(self.lignes.try_iter().collect::<Vec<_>>(), Vec::<String>::new());
        std::mem::take(&mut self.ecrit)
    }
}

impl Drop for Serveur {
    fn drop(&mut self) {
        let _ = self.enfant.kill();
        let _ = self.enfant.wait();
    }
}

fn copier(de: &Path, vers: &Path) {
    fs::create_dir_all(vers).unwrap();
    for e in fs::read_dir(de).unwrap().map(Result::unwrap) {
        let but = vers.join(e.file_name());
        if e.path().is_dir() {
            copier(&e.path(), &but);
        } else {
            fs::copy(e.path(), but).unwrap();
        }
    }
}

/// Décale toutes les dates pour que l'export soit d'aujourd'hui : les outils regardent les 12 derniers mois, et les données
/// du dépôt vieillissent.
fn rajeunir(exports: &Path) {
    let aujourd_hui = maille_core::aujourd_hui();
    for f in fs::read_dir(exports).unwrap().map(|e| e.unwrap().path()).collect::<Vec<_>>() {
        let nom = f.file_stem().unwrap().to_str().unwrap();
        let (genre, date) = nom.split_at(nom.len() - "AAAA-MM-JJ".len());
        let ecart = aujourd_hui - date.parse::<NaiveDate>().unwrap();
        let champ = |c: &str| c.parse::<NaiveDate>().map_or(c.to_string(), |d| (d + ecart).to_string());
        let ligne = |l: &str| l.split(';').map(champ).collect::<Vec<_>>().join(";") + "\n";
        let texte: String = fs::read_to_string(&f).unwrap().lines().map(ligne).collect();
        fs::remove_file(&f).unwrap();
        fs::write(exports.join(format!("{genre}{aujourd_hui}.csv")), texte).unwrap();
    }
}

/// Les données factices du dépôt, avec en plus des virements à une personne et des achats de titres, que la personne a
/// rangés dans une dépense ordinaire.
fn donnees(racine: &Path) {
    copier(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/racine"), racine);
    rajeunir(&racine.join("exports"));
    let releve = operations(racine).pop().unwrap();
    let mut csv = fs::read_to_string(&releve).unwrap();
    for (libelle, nature) in [("VIR INST CAMILLE TESTEUR ANNIVERSAIRE", "TRANSFER"), ("ACHAT TITRES AIR LIQUIDE", "")] {
        for jours in [10, 40] {
            let date = maille_core::aujourd_hui() - TimeDelta::days(jours);
            csv += &format!("98765432109;COMPTE COURANT;CHECKING;{date};{date};-20,00;{libelle};{libelle};{nature};;\n");
        }
    }
    fs::write(releve, csv).unwrap();
    let regles = fs::read_to_string(racine.join("regles.csv")).unwrap();
    let ajout = "CAMILLE TESTEUR;Cadeaux et dons\nAIR LIQUIDE;Cadeaux et dons\n";
    fs::write(racine.join("regles.csv"), format!("{}\n{ajout}", regles.trim_end())).unwrap();
    fs::create_dir_all(racine.join("trade-republic")).unwrap();
    let titres = "Name;ISIN;quantity;price;avgCost;netValue\n\
        Core MSCI World USD (Acc);IE00B4L5Y983;10.5;100.0;80.0;1050.00\nAir Liquide;FR0000120073;2;160.0;150.0;320.00\n";
    fs::write(racine.join("trade-republic/portefeuille.csv"), titres).unwrap();
}

fn operations(racine: &Path) -> Vec<PathBuf> {
    let exports = fs::read_dir(racine.join("exports")).unwrap().map(|e| e.unwrap().path());
    exports.filter(|f| f.file_name().unwrap().to_str().unwrap().starts_with("operations-")).collect()
}

/// Ce qui ne doit jamais sortir : numéros de compte, libellés tels que la banque les écrit, personnes, titres.
fn secrets(racine: &Path) -> Vec<String> {
    let mut secrets: Vec<String> =
        ["CAMILLE", "TESTEUR", "MSCI", "IE00B4L5Y983", "AIR LIQUIDE", "FR0000120073"].map(String::from).to_vec();
    for f in operations(racine) {
        for ligne in fs::read_to_string(f).unwrap().lines().skip(1) {
            let c: Vec<&str> = ligne.split(';').collect();
            secrets.push(c[0].to_uppercase());
            // les autres libellés sont le nom du commerçant
            if ["CARTE ", "PAIEMENT ", "PRLV ", "VIR ", "RETRAIT "].iter().any(|debut| c[7].starts_with(debut)) {
                secrets.push(c[7].to_uppercase());
            }
        }
    }
    secrets.sort();
    secrets.dedup();
    assert!(secrets.len() > 50, "données factices trop pauvres pour ce test : {secrets:?}");
    secrets
}

#[test]
fn conversation_complete_sans_fuite() {
    for version in ["2024-11-05", "2025-11-25", RECENTE] {
        let tmp = tempfile::tempdir().unwrap();
        donnees(tmp.path());
        let (mut s, presentation) = Serveur::ouvrir(tmp.path(), version);
        let consigne = presentation["instructions"].as_str().unwrap();
        assert!(consigne.contains("Aucun avis sur un titre nommé") && consigne.contains("vient d'une IA"), "{consigne}");
        for capacite in ["tools", "prompts"] {
            assert!(presentation["capabilities"][capacite].is_object(), "{presentation}");
        }

        let outils = s.demander("tools/list", json!({}))["tools"].clone();
        let noms: Vec<&str> = outils.as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap()).collect();
        assert_eq!(noms, ["budget", "categorie", "portefeuille", "memoire"]);
        assert_eq!(outils[0]["annotations"]["readOnlyHint"], true);
        assert_eq!(outils[0]["inputSchema"]["type"], "object");
        assert_eq!(
            outils[3]["annotations"],
            json!({"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false})
        );

        let (budget, erreur) = s.outil("budget", json!({}));
        assert!(!erreur, "{budget}");
        let budget: Value = serde_json::from_str(&budget).unwrap();
        let categories = budget["moyennes_par_mois"]["categories"].as_array().unwrap();
        assert!(budget["comptes"].as_array().is_some_and(|c| !c.is_empty()), "{budget}");
        for c in categories {
            let (detail, erreur) = s.outil("categorie", json!({"nom": c["nom"]}));
            assert!(!erreur, "{detail}");
        }
        let cadeaux: Value = serde_json::from_str(&s.outil("categorie", json!({"nom": "Cadeaux et dons"})).0).unwrap();
        assert_eq!(cadeaux["paiements_sans_nom"]["nombre"], 4, "{cadeaux}");
        let (inconnue, erreur) = s.outil("categorie", json!({"nom": "Fusées"}));
        assert!(erreur && inconnue.contains("Fusées"), "{inconnue}");
        let (portefeuille, erreur) = s.outil("portefeuille", json!({}));
        assert!(!erreur && portefeuille.contains("ETF et fonds"), "{portefeuille}");
        // il propose, la personne accepte dans l'app : d'ici là, rien n'est retenu
        let (note, erreur) = s.outil("memoire", json!({"contenu": "- Objectif : trois mois de dépenses de côté"}));
        assert!(!erreur && note.starts_with("Proposé."), "{note}");
        assert!(s.outil("memoire", json!({})).0.contains("vide"));
        let inconnu = s.repondre("tools/call", json!({"name": "virement", "arguments": {}}));
        assert_eq!(inconnu["error"]["message"], "Outil inconnu : virement.");

        let demandes = s.demander("prompts/list", json!({}))["prompts"].clone();
        for d in demandes.as_array().unwrap() {
            let texte = s.demander("prompts/get", json!({"name": d["name"]}))["messages"][0]["content"]["text"].clone();
            assert!(texte.as_str().unwrap().contains("`budget`"), "{texte}");
        }
        assert_eq!(demandes.as_array().unwrap().len(), 3);

        let ecrit = s.fermer().to_uppercase();
        for secret in secrets(tmp.path()) {
            assert!(!ecrit.contains(&secret), "« {secret} » est sorti (protocole {version})");
        }
    }
}

/// Claude Desktop, Claude Code et l'app peuvent lire en même temps, même la toute première fois (la base se crée alors).
#[test]
fn plusieurs_programmes_en_meme_temps() {
    let tmp = tempfile::tempdir().unwrap();
    donnees(tmp.path());
    std::thread::scope(|t| {
        for _ in 0..3 {
            t.spawn(|| {
                let (mut s, _) = Serveur::ouvrir(tmp.path(), "2025-11-25");
                for _ in 0..5 {
                    let (budget, erreur) = s.outil("budget", json!({}));
                    assert!(!erreur, "{budget}");
                }
                s.fermer();
            });
        }
    });
}

#[test]
fn sans_donnees_claude_dit_quoi_faire() {
    let tmp = tempfile::tempdir().unwrap();
    let racine = tmp.path().join("pas encore ouvert");
    let (mut s, _) = Serveur::ouvrir(&racine, "2025-11-25");
    let (texte, erreur) = s.outil("budget", json!({}));
    assert!(erreur && texte.contains("relie une banque ou importe un relevé"), "{texte}");
    s.fermer();
    assert!(!racine.exists(), "une question ne crée pas le dossier des données");
}
