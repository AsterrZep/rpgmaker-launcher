// ============================================================
//  RPG Maker Launcher - Services Module
// ============================================================
// Servicios externos:
// - sync: Sincronización de partidas guardadas
// - events: Sistema de eventos nativo
// - game_server: Servidor HTTP para juegos web
// ============================================================

pub mod sync;
pub mod webdav;
pub mod events;
pub mod game_server;
