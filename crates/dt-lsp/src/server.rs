use std::path::PathBuf;
use std::sync::Arc;

use arc_swap::ArcSwap;
use serde_json::Value;
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer};
use tracing::info;

use dt_index::Index;
use dt_watch::{FileWatcher, WatchEvent};

use crate::capabilities;
use crate::commands::{self, Plan};
use crate::definition;
use crate::diagnostics;
use crate::hover;
use crate::lens;
use crate::links;
use crate::nav;
use crate::references;
use crate::symbols;

pub struct DoctrackServer {
    client: Client,
    index: Arc<ArcSwap<Index>>,
}

impl DoctrackServer {
    /// Carry out a command's plan with `window/showDocument`. Returns false
    /// when nothing was opened, including when the client can't show
    /// documents.
    async fn run_plan(&self, plan: Plan) -> bool {
        let params = match plan {
            Plan::Show(p) => p,
            Plan::Nothing(why) => {
                self.client.show_message(MessageType::INFO, why).await;
                return false;
            }
            Plan::Pick(options) => {
                let actions: Vec<MessageActionItem> = options
                    .iter()
                    .map(|(title, _)| MessageActionItem {
                        title: title.clone(),
                        properties: Default::default(),
                    })
                    .collect();
                let choice = self
                    .client
                    .show_message_request(MessageType::INFO, "Open which note?", Some(actions))
                    .await;
                let Ok(Some(picked)) = choice else {
                    return false;
                };
                let Some((_, p)) = options.into_iter().find(|(t, _)| *t == picked.title) else {
                    return false;
                };
                p
            }
        };
        matches!(self.client.show_document(params).await, Ok(true))
    }
}

impl DoctrackServer {
    pub fn new(client: Client) -> Self {
        let index = Arc::new(ArcSwap::from_pointee(Index::new(
            PathBuf::new(),
            PathBuf::new(),
        )));
        Self { client, index }
    }
}

#[tower_lsp::async_trait]
impl LanguageServer for DoctrackServer {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        info!("doctrack-lsp initializing");

        if let Some(folders) = &params.workspace_folders
            && let Some(folder) = folders.first()
        {
            // `uri.path()` is percent-encoded: a workspace at
            // "/home/me/My Project" would come back as ".../My%20Project"
            // and every path built from it would miss.
            let Ok(root) = folder.uri.to_file_path() else {
                info!("workspace folder is not a local path: {}", folder.uri);
                return Ok(InitializeResult {
                    capabilities: capabilities::server_capabilities(),
                    server_info: Some(ServerInfo {
                        name: "doctrack-lsp".to_string(),
                        version: Some(env!("CARGO_PKG_VERSION").to_string()),
                    }),
                });
            };
            let vault_root = dt_index::vault_location::vault_root(&root);

            if vault_root.exists() {
                info!("found vault at {}", vault_root.display());

                let new_index = Index::new(root.clone(), vault_root.clone());
                if let Err(e) = new_index.build() {
                    info!("index build error: {e}");
                }

                // Atomically swap in the built index
                self.index.store(Arc::new(new_index));

                // Start file watcher with shared index and client
                let index = self.index.clone();
                let client = self.client.clone();
                tokio::spawn(async move {
                    run_watcher(index, client, vault_root, root).await;
                });
            } else {
                info!("no .doctrack/ vault found in workspace");
            }
        }

        Ok(InitializeResult {
            capabilities: capabilities::server_capabilities(),
            server_info: Some(ServerInfo {
                name: "doctrack-lsp".to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
        })
    }

    async fn initialized(&self, _: InitializedParams) {
        info!("doctrack-lsp initialized");
    }

    async fn shutdown(&self) -> Result<()> {
        info!("doctrack-lsp shutting down");
        let idx = Arc::clone(&arc_swap::Guard::into_inner(self.index.load()));
        if !idx.vault_root.as_os_str().is_empty() {
            let _ = tokio::task::spawn_blocking(move || idx.flush_symbol_cache()).await;
        }
        Ok(())
    }

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let index = self.index.load();
        Ok(hover::handle_hover(&index, params))
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        let index = self.index.load();
        Ok(definition::handle_goto_definition(&index, params))
    }

    async fn references(&self, params: ReferenceParams) -> Result<Option<Vec<Location>>> {
        let index = self.index.load();
        Ok(references::handle_references(&index, params))
    }

    async fn code_lens(&self, params: CodeLensParams) -> Result<Option<Vec<CodeLens>>> {
        let index = self.index.load();
        Ok(lens::handle_code_lens(&index, params))
    }

    async fn document_link(&self, params: DocumentLinkParams) -> Result<Option<Vec<DocumentLink>>> {
        let index = self.index.load();
        Ok(links::handle_document_link(&index, params))
    }

    async fn symbol(
        &self,
        params: WorkspaceSymbolParams,
    ) -> Result<Option<Vec<SymbolInformation>>> {
        let index = self.index.load();
        Ok(Some(symbols::handle_workspace_symbol(&index, params)))
    }

    async fn execute_command(&self, params: ExecuteCommandParams) -> Result<Option<Value>> {
        if params.command == nav::NOTES_FOR_FILE {
            let index = self.index.load();
            let targets = commands::list_notes_for_file(&index, &params.arguments);
            return Ok(Some(serde_json::to_value(targets).unwrap_or(Value::Null)));
        }
        let plan = {
            let index = self.index.load();
            match params.command.as_str() {
                nav::OPEN_NOTES => commands::plan_open_notes(&params.arguments),
                nav::OPEN_IN_OBSIDIAN => commands::plan_open_in_obsidian(&index, &params.arguments),
                other => {
                    return Err(tower_lsp::jsonrpc::Error::invalid_params(format!(
                        "unknown command {other}"
                    )));
                }
            }
        };
        Ok(Some(Value::Bool(self.run_plan(plan).await)))
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let index = self.index.load();
        let uri = params.text_document.uri;
        let Ok(path) = uri.to_file_path() else { return };

        if !index.code_symbols.contains_key(&path) {
            let _ = index.reindex_code_file(&path);
        }

        if path.starts_with(&index.vault_root) {
            let diags = diagnostics::check_note(&index, &path);
            self.client.publish_diagnostics(uri, diags, None).await;
        }
    }

    async fn did_save(&self, params: DidSaveTextDocumentParams) {
        let index = self.index.load();
        let uri = params.text_document.uri;
        let Ok(path) = uri.to_file_path() else { return };

        if path.starts_with(&index.vault_root) {
            let _ = index.reindex_note(&path);
            let diags = diagnostics::check_note(&index, &path);
            self.client.publish_diagnostics(uri, diags, None).await;
            let idx = Arc::clone(&arc_swap::Guard::into_inner(index));
            let _ = tokio::task::spawn_blocking(move || dt_index::nav::write(&idx)).await;
        } else if index.reindex_code_file(&path).is_ok() {
            let idx = Arc::clone(&arc_swap::Guard::into_inner(index));
            let _ = tokio::task::spawn_blocking(move || {
                idx.flush_symbol_cache();
                dt_index::nav::write(&idx);
            })
            .await;
        }
    }
}

async fn run_watcher(
    index: Arc<ArcSwap<Index>>,
    client: Client,
    vault_root: PathBuf,
    project_root: PathBuf,
) {
    let idx = index.load();
    let watcher = FileWatcher::new(
        // The watcher needs an Arc<Index> for reindexing — give it the current one.
        // DashMap mutations are visible through the Arc even after ArcSwap loads.
        Arc::clone(&arc_swap::Guard::into_inner(idx)),
        vault_root,
        project_root,
    );

    match watcher.start().await {
        Ok(mut rx) => {
            info!("file watcher started");
            let mut cache_dirty = false;
            let mut nav_dirty = false;
            let flush_sleep = tokio::time::sleep(std::time::Duration::from_secs(1));
            tokio::pin!(flush_sleep);

            loop {
                tokio::select! {
                    maybe_event = rx.recv() => {
                        let Some(event) = maybe_event else {
                            break;
                        };
                        let idx = index.load();
                        match &event {
                            WatchEvent::VaultNoteChanged(path) => {
                                info!("vault note changed: {}", path.display());
                                nav_dirty = true;
                                flush_sleep
                                    .as_mut()
                                    .reset(tokio::time::Instant::now() + std::time::Duration::from_secs(1));
                                if let Ok(uri) = Url::from_file_path(path) {
                                    let diags = diagnostics::check_note(&idx, path);
                                    client.publish_diagnostics(uri, diags, None).await;
                                }
                            }
                            WatchEvent::VaultNoteRemoved(path) => {
                                info!("vault note removed: {}", path.display());
                                idx.remove_note(path);
                                nav_dirty = true;
                                flush_sleep
                                    .as_mut()
                                    .reset(tokio::time::Instant::now() + std::time::Duration::from_secs(1));
                                if let Ok(uri) = Url::from_file_path(path) {
                                    client.publish_diagnostics(uri, vec![], None).await;
                                }
                            }
                            WatchEvent::CodeFileChanged(path) => {
                                info!("code file changed: {}", path.display());
                                cache_dirty = true;
                                nav_dirty = true;
                                flush_sleep
                                    .as_mut()
                                    .reset(tokio::time::Instant::now() + std::time::Duration::from_secs(1));
                            }
                            WatchEvent::CodeFileRemoved(path) => {
                                info!("code file removed: {}", path.display());
                                idx.remove_code_file(path);
                                cache_dirty = true;
                                nav_dirty = true;
                                flush_sleep
                                    .as_mut()
                                    .reset(tokio::time::Instant::now() + std::time::Duration::from_secs(1));
                            }
                        }
                    }
                    () = &mut flush_sleep, if cache_dirty || nav_dirty => {
                        let (symbols, navigation) = (cache_dirty, nav_dirty);
                        cache_dirty = false;
                        nav_dirty = false;
                        let idx = Arc::clone(&arc_swap::Guard::into_inner(index.load()));
                        let _ = tokio::task::spawn_blocking(move || {
                            if symbols {
                                idx.flush_symbol_cache();
                            }
                            if navigation {
                                dt_index::nav::write(&idx);
                            }
                        })
                        .await;
                    }
                }
            }

            if cache_dirty || nav_dirty {
                let idx = Arc::clone(&arc_swap::Guard::into_inner(index.load()));
                let _ = tokio::task::spawn_blocking(move || {
                    idx.flush_symbol_cache();
                    dt_index::nav::write(&idx);
                })
                .await;
            }
        }
        Err(e) => {
            info!("file watcher failed to start: {e}");
        }
    }
}
