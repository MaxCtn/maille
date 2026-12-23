//! L'Assistant, côté app : l'accès à Claude (clé API dans le trousseau du système, ou connexion `ant`) et les commandes
//! de l'interface. Le raisonnement, les outils et les échanges avec l'API sont dans maille_core::conseiller.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use maille_core::conseiller::transport::Https;
use maille_core::conseiller::{
    self, APP, ErreurApi, Evenement, Modele, Outils, OutilsLocaux, Reglages, VueFil, donnees, fil,
};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::{Racine, Verrou, prendre};

const PAS_D_ACCES: &str = "L'assistant n'a pas encore accès à Claude : colle une clé API Anthropic, ou connecte-toi \
avec « ant auth login » dans le Terminal.";

/// Une question à la fois ; `arret` interrompt celle en cours.
#[derive(Default)]
pub struct EtatConseiller {
    occupe: AtomicBool,
    arret: AtomicBool,
}

struct Occupe<'a>(&'a AtomicBool);

impl Drop for Occupe<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl EtatConseiller {
    fn prendre(&self) -> Option<Occupe<'_>> {
        self.occupe.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).ok().map(|_| Occupe(&self.occupe))
    }
}

// ---------- accès à Claude ----------

/// D'où vient l'accès à l'API.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origine {
    /// Variable ANTHROPIC_API_KEY (app lancée depuis le Terminal).
    Variable,
    /// Clé API enregistrée dans le trousseau par l'app.
    Trousseau,
    /// Connexion `ant auth login` à la console Anthropic.
    Ant,
}

struct Acces {
    origine: Origine,
    /// En-tête d'authentification : son nom, sa valeur.
    en_tete: (&'static str, String),
}

fn cle_valide(k: &str) -> bool {
    k.strip_prefix("sk-ant-")
        .is_some_and(|r| (20..=200).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
}

fn jeton_valide(j: &str) -> bool {
    (16..=4096).contains(&j.len()) && j.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b))
}

/// Dans l'ordre : variable d'environnement, clé du trousseau, connexion `ant`.
fn acces() -> Result<Acces, String> {
    let par_cle = |origine, cle| Acces { origine, en_tete: ("x-api-key", cle) };
    if let Some(k) = std::env::var("ANTHROPIC_API_KEY").ok().map(|k| k.trim().to_string()).filter(|k| cle_valide(k)) {
        return Ok(par_cle(Origine::Variable, k));
    }
    if let Some(k) = trousseau::lire().filter(|k| cle_valide(k)) {
        return Ok(par_cle(Origine::Trousseau, k));
    }
    let j = jeton_ant().ok_or_else(|| PAS_D_ACCES.to_string())?;
    Ok(Acces { origine: Origine::Ant, en_tete: ("authorization", format!("Bearer {j}")) })
}

/// Élément du trousseau qui garde la clé. À laisser tel quel même si l'app change de nom : sinon, clé perdue.
const SERVICE: &str = "Maille";
const COMPTE: &str = "anthropic";

/// Le Trousseau du Mac, le Gestionnaire d'identification de Windows, ou le trousseau de la session Linux (Secret Service).
/// Sur Mac, seul le programme qui a rangé la clé la relit librement. Tant que l'app n'est pas signée par Apple, une nouvelle
/// version compte pour un autre programme : le Mac demande à la personne si elle peut la lire.
mod trousseau {
    use super::{APP, COMPTE, SERVICE};
    use keyring::{Entry, Error};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    /// Ce que le trousseau a répondu, trouvée ou non : le Mac ne pose sa question qu'une fois par lancement, même refusée.
    static LUE: Mutex<Option<Option<String>>> = Mutex::new(None);

    fn lue() -> MutexGuard<'static, Option<Option<String>>> {
        LUE.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn lire() -> Option<String> {
        lue().get_or_insert_with(|| Entry::new(SERVICE, COMPTE).and_then(|e| e.get_password()).ok()).clone()
    }

    pub fn ecrire(cle: &str) -> Result<(), String> {
        effacer()?; // sur Mac, la clé rangée par une version précédente ne se remplace pas sur place
        Entry::new(SERVICE, COMPTE).and_then(|e| e.set_password(cle)).map_err(expliquer)?;
        *lue() = Some(Some(cle.into()));
        Ok(())
    }

    pub fn effacer() -> Result<(), String> {
        *lue() = Some(None);
        // `security` efface aussi, sans fenêtre, la clé d'une version précédente ; 44 : il n'y en avait pas
        #[cfg(target_os = "macos")]
        return match std::process::Command::new("/usr/bin/security")
            .args(["delete-generic-password", "-s", SERVICE, "-a", COMPTE])
            .output()
        {
            Ok(s) if s.status.success() || s.status.code() == Some(44) => Ok(()),
            _ => Err(format!("La clé n'a pas pu être retirée : efface l'élément « {SERVICE} » dans Trousseaux d'accès.")),
        };
        #[cfg(not(target_os = "macos"))]
        match Entry::new(SERVICE, COMPTE).and_then(|e| e.delete_credential()) {
            // pas de clé, ou pas de trousseau pour en garder une
            Ok(()) | Err(Error::NoEntry | Error::NoDefaultStore) => Ok(()),
            Err(e) => Err(expliquer(e)),
        }
    }

    fn expliquer(e: Error) -> String {
        match e {
            Error::NoDefaultStore if cfg!(windows) => "Le Gestionnaire d'identification de Windows ne répond pas.".into(),
            Error::NoDefaultStore => format!(
                "Aucun trousseau dans cette session pour garder la clé. Installe GNOME Keyring ou KDE Wallet, puis relance \
{APP}. Sinon, connecte-toi avec « ant auth login » dans le Terminal : l'assistant marche aussi comme ça."
            ),
            Error::NoStorageAccess(_) => "Le trousseau est verrouillé, ou pas encore créé. Ouvre-le, puis réessaie.".into(),
            e => format!("Le trousseau a refusé : {e}"),
        }
    }
}

fn enregistrer_cle(cle: &str) -> Result<(), String> {
    if !cle_valide(cle) {
        return Err("Ce n'est pas une clé API Anthropic : elle commence par « sk-ant- ». Crée-la sur platform.claude.com, \
rubrique API Keys."
            .into());
    }
    trousseau::ecrire(cle)
}

/// Les programmes `nom` là où les installateurs, Homebrew et Go les posent, puis dans le PATH : une app ouverte d'un clic
/// n'a pas celui du Terminal.
pub fn programmes(nom: &str) -> impl Iterator<Item = PathBuf> + '_ {
    let maison = std::env::home_dir().unwrap_or_default();
    let mut dossiers = vec![maison.join(".local").join("bin"), maison.join("go").join("bin")];
    if cfg!(unix) {
        dossiers.extend(["/opt/homebrew/bin", "/usr/local/bin", "/home/linuxbrew/.linuxbrew/bin"].map(PathBuf::from));
    }
    dossiers.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths));
    dossiers.into_iter().filter(|d| d.is_absolute()).map(move |d| d.join(nom)).filter(|p| p.is_file())
}

/// La CLI `ant` d'Anthropic.
fn ant() -> Option<PathBuf> {
    programmes(&format!("ant{}", std::env::consts::EXE_SUFFIX)).find(|p| est_un_binaire(p))
}

/// Faux pour un script : Apache Ant porte le même nom, et c'en est un.
fn est_un_binaire(f: &Path) -> bool {
    let mut debut = [0; 2];
    std::fs::File::open(f).and_then(|mut f| f.read_exact(&mut debut)).is_ok() && &debut != b"#!"
}

/// Jeton de la connexion `ant auth login` (`ant` le renouvelle s'il a expiré).
fn jeton_ant() -> Option<String> {
    let mut c = Command::new(ant()?);
    c.args(["auth", "print-credentials", "--access-token"]);
    #[cfg(windows)] // sans fenêtre de console devant l'app
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let s = sortie_avant(c, Duration::from_secs(20))?;
    let j = String::from_utf8(s.stdout).ok()?;
    let j = j.trim();
    (s.status.success() && jeton_valide(j)).then(|| j.to_string())
}

/// Lance `c` et rend sa sortie ; rien s'il ne démarre pas ou dépasse `delai`.
fn sortie_avant(mut c: Command, delai: Duration) -> Option<Output> {
    let mut enfant = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let fin = Instant::now() + delai;
    loop {
        match enfant.try_wait() {
            Ok(Some(_)) => return enfant.wait_with_output().ok(),
            Ok(None) if Instant::now() < fin => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = enfant.kill();
                let _ = enfant.wait();
                return None;
            }
        }
    }
}

/// Les outils locaux, chacun sous le verrou des calculs : `budget` peut importer un nouvel export dans la base.
struct OutilsVerrouilles<'a> {
    verrou: &'a Verrou,
    locaux: OutilsLocaux<'a>,
}

impl Outils for OutilsVerrouilles<'_> {
    fn executer(&mut self, nom: &str, entree: &Value) -> Result<String, String> {
        let _garde = prendre(&self.verrou.0);
        self.locaux.executer(nom, entree)
    }
}

// ---------- commandes ----------

#[derive(Serialize)]
pub struct EtatVue {
    /// D'où vient l'accès à Claude ; rien s'il faut le configurer.
    acces: Option<Origine>,
    /// La CLI `ant` est installée (pour dire quoi faire quand il n'y a pas d'accès).
    ant: bool,
    fil: VueFil,
    /// Conversation illisible : explication (une nouvelle conversation la range dans les archives).
    erreur: Option<String>,
    memoire: String,
    /// La mémoire que Claude propose à la place, en attente de l'accord de la personne.
    proposition: Option<String>,
    /// Jour (AAAA-MM-JJ) du dernier export de ses placements.
    portefeuille: Option<String>,
    occupe: bool,
}

#[derive(Debug, Serialize)]
pub struct ErreurVue {
    /// `acces`, `arret`, `occupe`, `fil`, `reseau`… ou le type d'erreur d'Anthropic.
    genre: String,
    message: String,
}

impl ErreurVue {
    fn new(genre: &str, message: impl Into<String>) -> Self {
        Self { genre: genre.into(), message: message.into() }
    }
}

impl From<ErreurApi> for ErreurVue {
    fn from(e: ErreurApi) -> Self {
        Self { message: e.pour_toi(), genre: e.genre }
    }
}

#[tauri::command]
pub async fn conseiller_etat(app: AppHandle) -> Result<EtatVue, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let racine = &app.state::<Racine>().0;
        let (vue, erreur) = match fil::charger(racine) {
            Ok(f) => (f.as_ref().map(fil::vue).unwrap_or_default(), None),
            Err(e) => (VueFil::default(), Some(format!("{e:#}"))),
        };
        EtatVue {
            acces: acces().ok().map(|a| a.origine),
            ant: ant().is_some(),
            fil: vue,
            erreur,
            memoire: fil::lire_memoire(racine).unwrap_or_default().trim().to_string(),
            proposition: fil::memoire_proposee(racine),
            portefeuille: donnees::dernier_export_portefeuille(racine).map(|(_, d)| d.to_string()),
            occupe: app.state::<EtatConseiller>().occupe.load(Ordering::SeqCst),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Pose une question. La réponse s'écrit au fil de l'eau par l'événement `conseiller-flux` (`{id, evenement}`) ;
/// la commande renvoie la conversation enregistrée. `modele` : `precis` (par défaut) ou `rapide`.
#[tauri::command]
pub async fn conseiller_demander(app: AppHandle, id: u64, question: String, modele: Option<Modele>) -> Result<VueFil, ErreurVue> {
    tauri::async_runtime::spawn_blocking(move || demander(&app, id, &question, modele.unwrap_or_default()))
        .await
        .map_err(|e| ErreurVue::new("interne", e.to_string()))?
}

fn demander(app: &AppHandle, id: u64, question: &str, modele: Modele) -> Result<VueFil, ErreurVue> {
    let etat = app.state::<EtatConseiller>();
    let _occupe = etat.prendre().ok_or_else(|| ErreurVue::new("occupe", "Une réponse est déjà en cours."))?;
    etat.arret.store(false, Ordering::SeqCst);
    let acces = acces().map_err(|m| ErreurVue::new("acces", m))?;
    let racine = app.state::<Racine>().0.clone();
    let aujourd_hui = maille_core::aujourd_hui();
    fil::preparer(&racine).map_err(|e| ErreurVue::new("fichier", format!("{e:#}")))?;
    let mut discussion = match fil::charger(&racine) {
        Ok(Some(mut f)) => {
            conseiller::mettre_a_jour(&mut f, aujourd_hui);
            f
        }
        Ok(None) => conseiller::nouveau_fil(&maille_core::maintenant(), aujourd_hui),
        Err(e) => return Err(ErreurVue::new("fil", format!("{e:#}"))),
    };
    let transport = Https::new(acces.en_tete.0, &acces.en_tete.1)?;
    let verrou = app.state::<Verrou>();
    let mut outils = OutilsVerrouilles { verrou: verrou.inner(), locaux: OutilsLocaux { racine: &racine, aujourd_hui } };
    let reglages = Reglages { modele, ..Reglages::default() };
    let mut emettre = |e: Evenement| {
        let _ = app.emit("conseiller-flux", json!({"id": id, "evenement": e}));
    };
    conseiller::repondre(&mut discussion, question, &transport, &mut outils, &etat.arret, &reglages, &mut emettre)?;
    fil::enregistrer(&racine, &discussion)
        .map_err(|e| ErreurVue::new("fichier", format!("Réponse reçue mais pas enregistrée : {e:#}")))?;
    Ok(fil::vue(&discussion))
}

#[tauri::command]
pub fn conseiller_arreter(app: AppHandle) {
    app.state::<EtatConseiller>().arret.store(true, Ordering::SeqCst);
}

/// Range la conversation en cours dans les archives (rien n'est effacé). La mémoire reste.
#[tauri::command]
pub fn conseiller_nouvelle(app: AppHandle) -> Result<(), String> {
    let etat = app.state::<EtatConseiller>();
    let _occupe = etat.prendre().ok_or("Une réponse est en cours : arrête-la d'abord.")?;
    fil::archiver(&app.state::<Racine>().0, &maille_core::maintenant()).map(|_| ()).map_err(|e| format!("{e:#}"))
}

/// La personne garde, ou non, la mémoire que Claude a proposée. `texte` : celle qu'elle a lue à l'écran.
#[tauri::command]
pub fn conseiller_trancher_memoire(app: AppHandle, texte: String, garder: bool) -> Result<(), String> {
    match fil::trancher_memoire(&app.state::<Racine>().0, &texte, garder) {
        Ok(true) => Ok(()),
        Ok(false) => Err("Claude a proposé autre chose entre-temps : relis avant de choisir.".into()),
        Err(e) => Err(format!("{e:#}")),
    }
}

/// Enregistre la clé API dans le trousseau. L'interface ne la garde pas : elle ne fait que passer.
#[tauri::command]
pub async fn conseiller_enregistrer_cle(cle: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || enregistrer_cle(cle.trim())).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn conseiller_oublier_cle() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(trousseau::effacer).await.map_err(|e| e.to_string())?
}

const LISEZ_MOI: &str = "LISEZ-MOI.txt";

fn texte_lisez_moi(dossier: &Path) -> String {
    let fichier = std::env::var_os("HOME")
        .and_then(|h| dossier.strip_prefix(h).ok().map(|r| format!("$HOME/{}", r.join("portefeuille.csv").display())))
        .unwrap_or_else(|| dossier.join("portefeuille.csv").display().to_string());
    format!(
        "Tes placements, pour l'assistant de {APP}

Dépose dans ce dossier l'export de ton portefeuille (fichier .csv). L'assistant lit le plus récent ;
tu peux garder ou supprimer les anciens.

Trade Republic, avec pytr (outil libre, non officiel), dans le Terminal :

  pipx install pytr                       (une seule fois)
  pytr portfolio --v2 -o \"{fichier}\"

pytr te demande ton numéro de téléphone (au format +33612345678) et ton code PIN, puis tu confirmes la
connexion dans l'app Trade Republic. Tu les tapes toi-même : {APP} ne les voit jamais, et pytr ne les
garde pas.

pytr n'exporte pas tes espèces. L'assistant te demandera ton solde s'il en a besoin ; tu peux aussi
l'ajouter à la fin du fichier, après chaque export, sur une ligne comme celle-ci :

  Espèces;;;;;1250,00

Sans pytr : un tableau fait à la main, une ligne par placement, colonnes séparées par des points-virgules.

  Nom;ISIN;Type;Quantité;Cours;Prix de revient;Valeur
  Espèces;;;;;;1250,00

Type : action, ETF, fonds, obligation ou crypto. Sans cette colonne, il est déduit du nom et de l'ISIN.

Claude ne reçoit que des totaux par type : jamais le nom ni l'ISIN d'un titre. Il ne passe aucun ordre.
"
    )
}

/// Éditeur de texte pour la mémoire (.md) : sur Mac et Windows, l'app par défaut pour ce type n'en est pas toujours un.
const EDITEUR: Option<&str> = if cfg!(target_os = "macos") {
    Some("TextEdit")
} else if cfg!(windows) {
    Some("notepad")
} else {
    None
};

/// Ouvre la mémoire dans l'éditeur de texte, ou le dossier des exports de placements (créés s'ils manquent).
#[tauri::command]
pub fn conseiller_ouvrir(app: AppHandle, quoi: String) -> Result<(), String> {
    let racine = &app.state::<Racine>().0;
    let erreur = |e: anyhow::Error| format!("{e:#}");
    let (chemin, avec) = match quoi.as_str() {
        "memoire" => {
            fil::preparer(racine).map_err(erreur)?;
            let f = fil::chemin_memoire(racine);
            if !f.exists() {
                fil::ecrire_prive(&f, b"").map_err(erreur)?;
            }
            (f, EDITEUR)
        }
        "portefeuille" => {
            let d = donnees::dossier_portefeuille(racine);
            fil::dossier_prive(&d).map_err(erreur)?;
            // réécrit quand le mode d'emploi change
            let (lisez_moi, texte) = (d.join(LISEZ_MOI), texte_lisez_moi(&d));
            if std::fs::read_to_string(&lisez_moi).ok().as_ref() != Some(&texte) {
                std::fs::write(&lisez_moi, texte).map_err(|e| format!("écriture de {LISEZ_MOI} impossible : {e}"))?;
            }
            (d, None)
        }
        _ => return Err(format!("rien à ouvrir pour « {quoi} »")),
    };
    tauri_plugin_opener::open_path(chemin, avec).map_err(|e| format!("ouverture impossible : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cles_et_jetons() {
        assert!(cle_valide(&format!("sk-ant-api03-{}", "a".repeat(90))));
        assert!(!cle_valide("sk-ant-court"));
        assert!(!cle_valide(&format!("sk-ant-api03-{}\" -X GET", "a".repeat(30))));
        assert!(!cle_valide(&format!("sk-proj-{}", "a".repeat(40))));
        assert!(jeton_valide(&format!("sk-ant-oat01-{}", "b".repeat(80))));
        assert!(!jeton_valide("{\"access_token\": \"x\"}"));
        assert!(!jeton_valide(&format!("{}\nheader = \"x: y\"", "c".repeat(40))));
    }

    #[test]
    fn apache_ant_n_est_pas_la_cli_d_anthropic() {
        let tmp = tempfile::tempdir().unwrap();
        let ecrire = |nom: &str, octets: &[u8]| {
            let f = tmp.path().join(nom);
            std::fs::write(&f, octets).unwrap();
            f
        };
        assert!(!est_un_binaire(&ecrire("apache", b"#! /bin/sh\nexec java org.apache.tools.ant.Main\n")));
        assert!(est_un_binaire(&ecrire("anthropic", b"\xcf\xfa\xed\xfe")));
        assert!(!est_un_binaire(tmp.path()));
        assert!(!est_un_binaire(&tmp.path().join("absent")));
    }

    #[test]
    fn lisez_moi_cite_le_dossier_et_son_tableau_se_lit() {
        let dossier = Path::new("/tmp/essai/trade-republic");
        let t = texte_lisez_moi(dossier);
        assert!(t.contains(&format!("pytr portfolio --v2 -o \"{}\"", dossier.join("portefeuille.csv").display())), "{t}");
        let lignes: Vec<&str> = t.lines().map(str::trim).filter(|l| l.contains(';') && !l.contains(" ;")).collect();
        let [pytr, entete, especes] = lignes[..] else { panic!("{lignes:?}") };
        for tableau in [format!("Name;ISIN;quantity;price;avgCost;netValue\n{pytr}\n"), format!("{entete}\n{especes}\n")] {
            assert_eq!(donnees::lire_portefeuille(&tableau).unwrap().liquidites, Some(1250.0), "{tableau}");
        }
    }
}
