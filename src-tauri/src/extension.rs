//! Brancher le Claude de la personne sur l'app : une extension Claude Desktop (`.mcpb`) fabriquée ici et ouverte en un
//! clic, ou la commande à copier pour Claude Code. Dans les deux cas, Claude lance cette app avec `--mcp` (voir `mcp`).

use std::ffi::OsString;
use std::io::{Cursor, ErrorKind, Write};
use std::path::{Path, PathBuf};

use maille_core::conseiller::{APP, fil};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::conseiller::programmes;
use crate::mcp;

const ICONE: &[u8] = include_bytes!("../icons/128x128@2x.png");
/// Dossier de données factices, transmis à Claude quand l'app elle-même s'en sert.
const RACINE: &str = "MAILLE_RACINE";

#[derive(Serialize)]
pub struct ClaudeVue {
    /// Claude Desktop est installé.
    desktop: bool,
    /// Claude Code (la commande `claude`) est installé.
    code: bool,
    /// Commande à copier pour Claude Code ; vide s'il y a un `probleme`.
    commande: String,
    /// Ce qui empêche de brancher Claude pour l'instant (app lancée d'un emplacement provisoire).
    probleme: Option<String>,
}

#[tauri::command(async)]
pub fn claude_etat() -> ClaudeVue {
    let (commande, probleme) = match programme() {
        Ok(p) => (commande(&p, std::env::var_os(RACINE), cfg!(windows)), None),
        Err(e) => (String::new(), Some(e)),
    };
    let claude: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    ClaudeVue { desktop: claude_desktop(), code: claude.iter().any(|n| programmes(n).next().is_some()), commande, probleme }
}

/// Fabrique l'extension et l'ouvre : Claude Desktop montre alors sa fenêtre d'installation, c'est la personne qui accepte.
/// Renvoie le chemin du fichier.
#[tauri::command(async)]
pub fn claude_extension(app: AppHandle) -> Result<String, String> {
    let programme = programme()?;
    if !claude_desktop() {
        return Err("Claude Desktop n'est pas installé. Télécharge-le sur claude.com/download, ouvre-le une fois, puis recommence.".into());
    }
    let ecriture = |e: String| format!("écriture de l'extension impossible : {e}");
    let dossier = app.path().app_data_dir().map_err(|e| ecriture(e.to_string()))?;
    std::fs::create_dir_all(&dossier).map_err(|e| ecriture(e.to_string()))?;
    let fichier = dossier.join(format!("{APP}.mcpb"));
    let extension = fabriquer(&programme, std::env::var_os(RACINE)).map_err(|e| ecriture(format!("{e:#}")))?;
    fil::ecrire_prive(&fichier, &extension).map_err(|e| ecriture(format!("{e:#}")))?;
    tauri_plugin_opener::open_path(&fichier, None::<&str>)
        .map_err(|e| format!("Claude Desktop n'a pas ouvert l'extension ({e}). Ouvre toi-même {}.", fichier.display()))?;
    Ok(fichier.display().to_string())
}

// ---------- où est l'app, où est Claude ----------

/// Le programme que Claude lancera : son chemin doit rester valable quand l'app est fermée.
fn programme() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("emplacement de {APP} inconnu : {e}"))?;
    emplacement(exe, std::env::var_os("APPIMAGE"), std::env::var_os("APPDIR"))
}

fn emplacement(exe: PathBuf, appimage: Option<OsString>, appdir: Option<OsString>) -> Result<PathBuf, String> {
    // AppImage : le programme est dans un montage provisoire, le fichier que la personne a téléchargé reste
    if let (Some(fichier), Some(montage)) = (appimage, appdir)
        && exe.starts_with(&montage)
    {
        return Ok(PathBuf::from(fichier));
    }
    // Mac : macOS lance une app téléchargée et pas encore déplacée depuis une copie provisoire
    let copie_provisoire = exe.components().any(|c| c.as_os_str() == "AppTranslocation");
    if cfg!(target_os = "macos") && (copie_provisoire || image_disque(&exe)) {
        return Err(format!(
            "{APP} n'est pas encore installé : il tourne depuis un emplacement provisoire. Glisse {APP} dans le dossier \
Applications, ouvre-le de là, puis recommence."
        ));
    }
    Ok(exe)
}

/// L'app est sur une image disque (.dmg) : un volume à part, en lecture seule. Rien n'est écrit.
fn image_disque(exe: &Path) -> bool {
    let infos = exe.ancestors().nth(2).map(|d| d.join("Info.plist")).unwrap_or_default();
    exe.starts_with("/Volumes")
        && std::fs::OpenOptions::new().append(true).open(infos).is_err_and(|e| e.kind() == ErrorKind::ReadOnlyFilesystem)
}

fn claude_desktop() -> bool {
    if cfg!(target_os = "macos") {
        let applications = [PathBuf::from("/Applications"), std::env::home_dir().unwrap_or_default().join("Applications")];
        applications.iter().any(|d| d.join("Claude.app").is_dir())
    } else if cfg!(windows) {
        // l'app du Microsoft Store ou de claude.com (paquet « Claude_… »), ou l'ancien installateur
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
        let paquet = |e: std::fs::DirEntry| e.file_name().to_string_lossy().starts_with("Claude_");
        std::fs::read_dir(local.join("Packages")).is_ok_and(|d| d.flatten().any(paquet))
            || local.join("AnthropicClaude").join("claude.exe").is_file()
    } else {
        programmes("claude-desktop").next().is_some()
    }
}

// ---------- commande et extension ----------

/// Commande qui ajoute l'app à Claude Code, pour tous les projets de la personne.
fn commande(programme: &Path, racine: Option<OsString>, windows: bool) -> String {
    let citer = |t: &str| if windows { format!("\"{t}\"") } else { format!("'{}'", t.replace('\'', r"'\''")) };
    let donnees = racine.map(|r| format!("--env {} ", citer(&format!("{RACINE}={}", r.to_string_lossy())))).unwrap_or_default();
    // sans guillemets, PowerShell garde `--` pour lui quand `claude` est un script (installé par npm)
    let suite = if windows { r#""--""# } else { "--" };
    format!("claude mcp add {donnees}--scope user {} {suite} {} --mcp", mcp::NOM, citer(&programme.to_string_lossy()))
}

/// Lanceur glissé dans l'extension : le format exige un programme à l'intérieur. Claude, lui, lance l'app directement.
fn lanceur(programme: &Path) -> (&'static str, String) {
    let p = programme.to_string_lossy();
    if cfg!(windows) {
        ("lancer.cmd", format!("@\"{}\" --mcp\r\n", p.replace('%', "%%")))
    } else {
        ("lancer", format!("#!/bin/sh\nexec '{}' --mcp\n", p.replace('\'', r"'\''")))
    }
}

/// Description de l'extension (format MCPB 0.3). Claude Desktop la montre avant d'installer.
fn manifeste(programme: &Path, racine: Option<OsString>) -> Value {
    let systeme = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        autre => autre,
    };
    let env = racine.map(|r| json!({RACINE: r.to_string_lossy()})).unwrap_or_else(|| json!({}));
    json!({
        "manifest_version": "0.3",
        "name": mcp::NOM,
        "display_name": APP,
        "version": env!("CARGO_PKG_VERSION"),
        "description": format!("Pose à Claude des questions sur ton budget, avec les chiffres de {APP}."),
        "long_description": format!("{APP} garde tes comptes sur ton ordinateur. Cette extension laisse Claude en lire des \
résumés : soldes, dépenses par catégorie et par mois, placements par type. Jamais la liste des opérations, un numéro de \
compte ou le nom d'un titre. Ce que Claude lit pour te répondre est envoyé à Anthropic. Claude peut se tromper : la décision te \
revient."),
        "author": {"name": APP},
        "icon": "icone.png",
        "server": {
            "type": "binary",
            "entry_point": lanceur(programme).0,
            "mcp_config": {"command": programme.to_string_lossy(), "args": ["--mcp"], "env": env}
        },
        "tools": mcp::outils().iter().map(|o| json!({"name": o.name, "description": o.title})).collect::<Vec<_>>(),
        "prompts": mcp::DEMANDES.iter()
            .map(|d| json!({"name": d.nom, "description": d.description, "text": d.texte}))
            .collect::<Vec<_>>(),
        "compatibility": {"platforms": [systeme]}
    })
}

/// Le fichier `.mcpb` : un zip du manifeste, de l'icône et du lanceur.
fn fabriquer(programme: &Path, racine: Option<OsString>) -> anyhow::Result<Vec<u8>> {
    let (nom_lanceur, lanceur) = lanceur(programme);
    let manifeste = serde_json::to_vec_pretty(&manifeste(programme, racine))?;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (nom, droits, octets) in
        [("manifest.json", 0o644, &manifeste[..]), ("icone.png", 0o644, ICONE), (nom_lanceur, 0o755, lanceur.as_bytes())]
    {
        zip.start_file(nom, options.unix_permissions(droits))?;
        zip.write_all(octets)?;
    }
    Ok(zip.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn commande_bien_citee() {
        let p = Path::new("/Applications/Mes apps/L'app.app/Contents/MacOS/app");
        assert_eq!(
            commande(p, None, false),
            format!(r"claude mcp add --scope user {} -- '/Applications/Mes apps/L'\''app.app/Contents/MacOS/app' --mcp", mcp::NOM)
        );
        assert_eq!(
            commande(Path::new(r"C:\Program Files\App\app.exe"), Some("C:\\essai 1".into()), true),
            format!(
                r#"claude mcp add --env "{RACINE}=C:\essai 1" --scope user {} "--" "C:\Program Files\App\app.exe" --mcp"#,
                mcp::NOM
            )
        );
    }

    #[test]
    fn emplacements_provisoires() {
        let ici = |exe: &str| emplacement(exe.into(), None, None);
        let installe = "/Applications/App.app/Contents/MacOS/app";
        assert_eq!(ici(installe), Ok(installe.into()));
        let provisoire = "/private/var/folders/x/T/AppTranslocation/0A1B/d/App.app/Contents/MacOS/app";
        assert_eq!(ici(provisoire).is_err_and(|e| e.contains("Applications")), cfg!(target_os = "macos"));

        // AppImage : le fichier téléchargé, sauf si ces variables viennent d'une autre AppImage (un terminal, par exemple)
        let (fichier, montage) = (Some("/home/x/App.AppImage".into()), Some("/tmp/.mount_App1".into()));
        assert_eq!(
            emplacement("/tmp/.mount_App1/usr/bin/app".into(), fichier.clone(), montage.clone()),
            Ok("/home/x/App.AppImage".into())
        );
        assert_eq!(emplacement("/usr/bin/app".into(), fichier, montage), Ok("/usr/bin/app".into()));
    }

    #[test]
    fn extension_relue() {
        let programme = Path::new("/Applications/L'app.app/Contents/MacOS/app");
        let mut zip = zip::ZipArchive::new(Cursor::new(fabriquer(programme, None).unwrap())).unwrap();
        assert_eq!(zip.len(), 3);
        let mut lire = |nom: &str| {
            let mut f = zip.by_name(nom).unwrap();
            let mut octets = Vec::new();
            f.read_to_end(&mut octets).unwrap();
            (octets, f.unix_mode().unwrap_or_default() & 0o777)
        };
        let m: Value = serde_json::from_slice(&lire("manifest.json").0).unwrap();
        assert_eq!(m["server"]["mcp_config"], json!({"command": programme.to_str(), "args": ["--mcp"], "env": {}}));
        assert_eq!(m["tools"].as_array().unwrap().len(), 4);
        assert_eq!(m["prompts"].as_array().unwrap().len(), 3);
        assert!(lire(m["icon"].as_str().unwrap()).0.starts_with(b"\x89PNG"));
        let (lanceur, droits) = lire(m["server"]["entry_point"].as_str().unwrap());
        assert!(cfg!(windows) || droits == 0o755, "le lanceur doit être exécutable : {droits:o}");
        assert!(String::from_utf8(lanceur).unwrap().contains("--mcp"));
    }

    /// Écrit une extension pour l'outil officiel : `ESSAI_MCPB=<fichier> cargo test --lib -- --ignored extension`, puis
    /// `npx @anthropic-ai/mcpb unpack <fichier> <dossier>` et `npx @anthropic-ai/mcpb validate <dossier>/manifest.json`.
    #[test]
    #[ignore = "écrit un fichier"]
    fn extension_a_valider() {
        let fichier = std::env::var_os("ESSAI_MCPB").expect("ESSAI_MCPB");
        let programme = std::env::var_os("ESSAI_PROGRAMME").map_or_else(|| std::env::current_exe().unwrap(), PathBuf::from);
        std::fs::write(fichier, fabriquer(&programme, std::env::var_os(RACINE)).unwrap()).unwrap();
    }
}
