// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `--mcp` : pas de fenêtre, seulement un serveur pour le Claude de la personne
    if std::env::args_os().skip(1).any(|a| a == "--mcp") {
        std::process::exit(maille_lib::mcp::servir());
    }
    maille_lib::run()
}
