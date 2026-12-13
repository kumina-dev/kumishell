use rmcp::{
    ErrorData as McpError, ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::*,
    schemars, tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};
use tauri::AppHandle;

use crate::kumidoro;

const ADDRESS: &str = "127.0.0.1:7341";

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct StartArgs {
    /// Short label for what the session is about, e.g. a project name.
    pub label: Option<String>,
    /// Focus length in minutes. Omit to use the configured default.
    pub focus_minutes: Option<u64>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct DurationArgs {
    /// New default focus length in minutes.
    pub focus_minutes: Option<u64>,
    /// New break length in minutes.
    pub break_minutes: Option<u64>,
}

#[derive(Clone)]
pub struct Kumidoro {
    app: AppHandle,
    tool_router: ToolRouter<Kumidoro>,
}

fn reply(text: String) -> Result<CallToolResult, McpError> {
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

#[tool_router]
impl Kumidoro {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            tool_router: Self::tool_router(),
        }
    }

    fn changed(&self) -> Result<CallToolResult, McpError> {
        kumidoro::emit(&self.app);
        reply(serde_json::to_string(&kumidoro::status()).unwrap_or_default())
    }

    #[tool(description = "Start a focus session. Replaces any running session.")]
    fn start(&self, Parameters(args): Parameters<StartArgs>) -> Result<CallToolResult, McpError> {
        kumidoro::start(args.label, args.focus_minutes);
        self.changed()
    }

    #[tool(description = "Pause the current session or break.")]
    fn pause(&self) -> Result<CallToolResult, McpError> {
        kumidoro::pause();
        self.changed()
    }

    #[tool(description = "Resume a paused session or break.")]
    fn resume(&self) -> Result<CallToolResult, McpError> {
        kumidoro::resume();
        self.changed()
    }

    #[tool(description = "Stop the timer completely and return to idle.")]
    fn stop(&self) -> Result<CallToolResult, McpError> {
        kumidoro::stop();
        self.changed()
    }

    #[tool(
        description = "Current phase (idle, focus or break), session label and whether it is paused. \
        If the phase is break, the user should be resting: nudge them to step away instead of continuing work."
    )]
    fn status(&self) -> Result<CallToolResult, McpError> {
        reply(serde_json::to_string(&kumidoro::status()).unwrap_or_default())
    }

    #[tool(
        description = "Change the default focus and/or break length in minutes. Saved across restarts."
    )]
    fn set_durations(
        &self,
        Parameters(args): Parameters<DurationArgs>,
    ) -> Result<CallToolResult, McpError> {
        let (focus, rest) = kumidoro::set_durations(args.focus_minutes, args.break_minutes);
        reply(format!("focus {focus} min, break {rest} min"))
    }
}

#[tool_handler]
impl ServerHandler for Kumidoro {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::from_build_env())
            .with_instructions(
                "Kumidoro is the user's pomodoro timer. It deliberately never reveals time left: \
                 never estimate or mention remaining time to the user. Start a session when the user \
                 starts focused work, and respect breaks."
                    .to_string(),
            )
    }
}

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let service = StreamableHttpService::new(
            move || Ok(Kumidoro::new(app.clone())),
            LocalSessionManager::default().into(),
            StreamableHttpServerConfig::default(),
        );
        let router = axum::Router::new().route_service("/mcp", service);
        match tokio::net::TcpListener::bind(ADDRESS).await {
            Ok(listener) => {
                let _ = axum::serve(listener, router).await;
            }
            Err(e) => eprintln!("kumidoro mcp: {e}"),
        }
    });
}
