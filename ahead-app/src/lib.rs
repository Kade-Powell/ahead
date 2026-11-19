//! AHEAD Application - GPUI & gpui-kit native editor shell.

pub mod app;
pub mod code_panel;
mod command_palette;
mod concept_explainer;
pub mod debug_bar;
pub mod explorer_panel;
pub mod extensions_panel;
mod go_to_line;
mod help_panel;
mod lsp_snippet;
pub mod proxy_client;
pub mod quick_open;
pub mod ross;
pub mod session_panel;
pub mod settings_panel;
pub mod shell_environment;
pub mod terminal;
pub mod terminal_panel;
mod theme;
pub mod threads_panel;
pub mod workspace_panels;
pub use app::launch;
