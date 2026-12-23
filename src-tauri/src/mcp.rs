//! Serveur MCP local (`--mcp`) : le Claude de la personne (Claude Desktop, Claude Code…) lit les mêmes résumés que
//! l'Assistant de l'app, avec les mêmes limites. Il parle JSON-RPC sur l'entrée et la sortie standard : rien d'autre ne
//! doit s'y écrire.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use maille_core::conseiller::{self, APP, Outils, OutilsLocaux};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams, GetPromptResponse,
    GetPromptResult, Implementation, ListPromptsResult, ListToolsResult, PaginatedRequestParams, Prompt, PromptMessage, Role,
    ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::{QuitReason, RequestContext, RoleServer, ServerInitializeError};
use rmcp::{ErrorData, ServerHandler, ServiceExt};
use serde_json::Value;

/// Nom technique du serveur : dans la configuration de Claude et dans l'extension.
pub const NOM: &str = env!("CARGO_PKG_NAME");

/// Demande prête à l'emploi, proposée dans le menu de Claude.
pub struct Demande {
    pub nom: &'static str,
    pub titre: &'static str,
    pub description: &'static str,
    pub texte: &'static str,
}

pub const DEMANDES: [Demande; 3] = [
    Demande {
        nom: "bilan_du_mois",
        titre: "Bilan du mois",
        description: "Où en est ton mois, et ce qui a changé.",
        texte: "Fais le bilan de mon mois en cours avec `budget` : ce qui est entré, ce qui est sorti, ce que j'ai mis de côté \
et ce qu'il me reste à dépenser avant la paie. Compare avec ma moyenne des mois précédents. Montre les trois catégories qui \
ont le plus changé, en regardant leur détail avec `categorie`, puis les prélèvements qui arrivent. Termine par une seule \
chose à surveiller d'ici la fin du mois.",
    },
    Demande {
        nom: "fonds_d_urgence",
        titre: "Fonds d'urgence",
        description: "Combien de mois ton épargne de précaution peut couvrir.",
        texte: "Combien de mois de dépenses couvre mon épargne de précaution ? Avec `budget`, prends l'argent disponible tout de \
suite (comptes courants et livrets, pas les placements) et mes dépenses moyennes par mois. Montre le calcul, puis situe le \
résultat par rapport au repère habituel de 3 à 6 mois. S'il en manque, dis combien, et en combien de temps j'y arrive à mon \
rythme d'épargne actuel.",
    },
    Demande {
        nom: "ou_reduire",
        titre: "Où réduire",
        description: "Les dépenses à alléger, de la plus simple à la plus contraignante.",
        texte: "Où puis-je réduire mes dépenses sans trop me priver ? Avec `budget`, repère les catégories qui pèsent le plus et \
celles qui augmentent, regarde le détail des deux ou trois principales avec `categorie`, et passe mes abonnements en revue \
(si `budget` n'en liste aucun, la catégorie « Abonnements »). Propose cinq pistes au plus, avec le gain par mois et par an, \
de la plus simple à la plus contraignante.",
    },
];

/// Les outils de l'Assistant qui tournent ici. La recherche web n'en est pas : le Claude de la personne a la sienne.
pub fn outils() -> Vec<Tool> {
    let Value::Array(liste) = conseiller::outils() else { return Vec::new() };
    liste
        .into_iter()
        .filter_map(|o| {
            let (titre, annotations) = match o["name"].as_str()? {
                "budget" => ("Budget des 12 derniers mois", ToolAnnotations::new().read_only(true)),
                "categorie" => ("Détail d'une catégorie", ToolAnnotations::new().read_only(true)),
                "portefeuille" => ("Placements par type", ToolAnnotations::new().read_only(true)),
                // n'écrit qu'une proposition : la personne la garde ou non, dans l'app
                "memoire" => ("Mémoire", ToolAnnotations::new().read_only(false).destructive(false).idempotent(true)),
                _ => return None,
            };
            let (nom, description) = (o["name"].as_str()?.to_string(), o["description"].as_str()?.to_string());
            let entree = Arc::new(o["input_schema"].as_object()?.clone());
            Some(Tool::new(nom, description, entree).with_title(titre).with_annotations(annotations.open_world(false)))
        })
        .collect()
}

struct Serveur {
    racine: PathBuf,
    outils: Vec<Tool>,
    /// Un calcul à la fois : `budget` peut importer un nouvel export dans la base.
    verrou: Arc<Mutex<()>>,
}

impl ServerHandler for Serveur {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().enable_prompts().build())
            .with_server_info(Implementation::new(NOM, env!("CARGO_PKG_VERSION")).with_title(APP))
            .with_instructions(conseiller::instructions())
    }

    fn get_tool(&self, nom: &str) -> Option<Tool> {
        self.outils.iter().find(|o| o.name == nom).cloned()
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.outils.clone()))
    }

    async fn call_tool(
        &self,
        demande: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let nom = demande.name.to_string();
        if self.get_tool(&nom).is_none() {
            return Err(ErrorData::invalid_params(format!("Outil inconnu : {nom}."), None));
        }
        let entree = Value::Object(demande.arguments.unwrap_or_default());
        let (racine, verrou) = (self.racine.clone(), self.verrou.clone());
        let resultat = tauri::async_runtime::spawn_blocking(move || {
            let _garde = verrou.lock().unwrap_or_else(PoisonError::into_inner);
            OutilsLocaux { racine: &racine, aujourd_hui: maille_core::aujourd_hui() }.executer(&nom, &entree)
        })
        .await
        .unwrap_or_else(|_| Err(format!("{APP} n'a pas pu lire tes données. Ouvre l'app pour voir ce qui se passe.")));
        // une erreur que Claude peut lire et expliquer, pas une panne du serveur
        Ok(match resultat {
            Ok(texte) => CallToolResult::success(vec![ContentBlock::text(texte)]),
            Err(texte) => CallToolResult::error(vec![ContentBlock::text(texte)]),
        }
        .into())
    }

    async fn list_prompts(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        let demandes = DEMANDES.iter().map(|d| Prompt::new(d.nom, Some(d.description), None).with_title(d.titre));
        Ok(ListPromptsResult::with_all_items(demandes.collect()))
    }

    async fn get_prompt(
        &self,
        demande: GetPromptRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        let d = DEMANDES
            .iter()
            .find(|d| d.nom == demande.name)
            .ok_or_else(|| ErrorData::invalid_params(format!("Demande inconnue : {}.", demande.name), None))?;
        Ok(GetPromptResult::new(vec![PromptMessage::new_text(Role::User, d.texte)]).with_description(d.description).into())
    }
}

/// Répond à Claude jusqu'à ce qu'il ferme la connexion ; renvoie le code de sortie du programme.
pub fn servir() -> i32 {
    let serveur = Serveur { racine: maille_core::racine_par_defaut(), outils: outils(), verrou: Arc::default() };
    let fin = tauri::async_runtime::block_on(async {
        match serveur.serve(rmcp::transport::stdio()).await {
            Ok(service) => match service.waiting().await {
                Ok(QuitReason::JoinError(e)) | Err(e) => Err(e.to_string()),
                Ok(_) => Ok(()),
            },
            // fermé avant la première demande : rien à signaler
            Err(ServerInitializeError::ConnectionClosed(_)) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    });
    match fin {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{APP} : la connexion avec Claude s'est interrompue ({e})."); // dans le journal de Claude
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outils_et_demandes() {
        let outils = outils();
        let noms: Vec<&str> = outils.iter().map(|o| &*o.name).collect();
        assert_eq!(noms, ["budget", "categorie", "portefeuille", "memoire"]);
        for o in &outils {
            let a = o.annotations.as_ref().unwrap();
            assert_eq!(a.read_only_hint, Some(o.name != "memoire"), "{}", o.name);
            assert_eq!(a.open_world_hint, Some(false), "{}", o.name);
            assert!(o.title.is_some() && o.description.is_some());
        }
        let memoire = outils[3].annotations.as_ref().unwrap();
        assert_eq!((memoire.destructive_hint, memoire.idempotent_hint), (Some(false), Some(true)));

        // les demandes ne citent que des outils qui existent
        for d in &DEMANDES {
            for cite in d.texte.split('`').skip(1).step_by(2) {
                assert!(noms.contains(&cite), "{} cite {cite}", d.nom);
            }
        }
    }
}
