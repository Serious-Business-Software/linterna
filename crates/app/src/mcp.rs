//! `linterna mcp`: an MCP server over stdio with one tool per agent command. Stdout carries only protocol messages;
//! logs go to stderr. Clients can also read the bundled agent guide and choose a startup prompt.

use agent::{AgentError, Command, Engine, ErrorCode, Progress, Response, parse_command};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams,
    GetPromptResponse, GetPromptResult, Implementation, JsonObject, ListPromptsResult,
    ListResourceTemplatesResult, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ProgressNotificationParam, ProgressToken, Prompt, PromptMessage, ReadResourceRequestParams,
    ReadResourceResponse, ReadResourceResult, Resource, ResourceContents, Role, ServerCapabilities,
    ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, Peer, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::runtime::Handle;
use tokio::sync::Mutex;

/// Each command's tool name and the response tag it answers with.
const TOOLS: [(&str, &str); 21] = [
    ("games", "games"),
    ("schema", "schema"),
    ("open", "opened"),
    ("step", "stepped"),
    ("seek", "tick"),
    ("state", "state"),
    ("capture", "captured"),
    ("inspect_3d", "inspected_3d"),
    ("spatial_check", "spatial_checked"),
    ("hash", "tick"),
    ("fork", "opened"),
    ("save", "saved"),
    ("load", "opened"),
    ("verify", "verified"),
    ("branch", "branched"),
    ("repro", "reproduced"),
    ("close", "closed"),
    ("ui", "ui"),
    ("goals", "goals"),
    ("query", "queried"),
    ("tool", "tool"),
];

const GUIDE_URI: &str = "linterna://docs/agent-interface";
const GUIDE_MIME_TYPE: &str = "text/markdown";
const GUIDE: &str = include_str!("../../../docs/AGENT-INTERFACE.md");

const START_PROMPT: &str = "getting-started";
const START_DESCRIPTION: &str =
    "Find a game, inspect its configuration, and start a headless session.";
const START_MESSAGE: &str = "Help me start a headless Linterna session. Use `games` to find the available games. \
If I have not named a game, ask me to choose one. Use `schema` to read the chosen game's configuration and defaults. \
Use `open` with my requested settings and a seed of 1 if I did not give one. Tell me the seed, session ID and current tick.";

/// What the server tells a client about itself when it connects, so an agent can start without other docs.
const INSTRUCTIONS: &str = "Linterna runs deterministic games headlessly. Call `games` to list them and `schema` for a \
game's config and its default. `open` starts a session (ids s1, s2, ...) at tick 0. `step` advances it: `inputs` is \
one {\"players\": [...]} object held for every tick, or an array of them, one per tick; `players` lists one to \
four players (the rest are idle), each with optional `axis` [x, y] (each -1..=1, default [0, 0]) and `buttons` \
(default 0), an optional `mouse` object (`pos`, `buttons`, `wheel`), and an optional `aim` array of four \
slots, each null or [x, y] in -32767..=32767 with positive right and up (a stick aim; [0, 0] records as null). `state` reads the state, whole or at a JSON \
pointer such as /paddle_y/0; `hash` gives the tick and state hash; `capture` renders a PNG and returns its path. \
`fork` copies a session, `seek` moves one to any recorded tick (stepping after seeking back replaces the future), \
`save` writes its replay (pass `compact: true` for compact single-line JSON instead of pretty-printed JSON), `load` verifies the replay through the requested tick before opening a session, and `verify` checks the whole replay and reports the first tick that differs. \
`branch` re-runs a replay (a `path` or an open `session`) beside a copy with its config changed by `sets` and/or its \
inputs replaced from tick `at`, and reports the first tick they differ and diffs of named state; a config change needs \
`watch`, `ignore` or `ignore_initial` to be judged by its effects, since games keep their tuning in their state. \
`repro` turns a bug report (a report folder or its bundle.json) into a regression test in a tests folder: it checks \
the report reproduces bit for bit, then writes a test that pins its hash, or with `expect` (a query such as \
\"/alive == true\") one that asserts it at the report tick and fails until the bug is fixed. \
`close` ends a session. `ui` lists a session's widgets (role, id, rectangle, text, value, flags); an inputs object \
drives them with an optional `ui` action such as {\"activate\": \"menu.play\"} (a widget named by key or key#index) or \
{\"navigate\": \"down\"}, `step` answers list any dropped action in `ui_rejected`, and an optional `max_events` caps returned events (omitted extras are counted in `events_omitted`). `goals` evaluates or tunes a \
goals file (by `path` or inline as `goals`) with a game's bots (listed by `games`) and answers with the report's goal \
table and kept replays, which `load` opens at their `tick`. `query` asks questions of a replay file, such as \
{\"changed\": \"/scores\"} for every tick a value changed or {\"stuck\": {\"pointer\": \"/pos\", \"seconds\": 5}} \
for where a value stayed put (also `when`, `events`, `values`, and `probes` for the decision details a game \
publishes), and answers with ticks and values and a summary. `tool` lets the user \
tune values by hand: it opens a panel of sliders in their running game and tells you what they changed. Every path resolves inside the server's root. Errors name the problem and list the valid choices.";

/// The variant of a tagged-enum schema whose `tag` property is the constant `name`, with the enum's `$defs` added
/// so its references resolve.
fn variant(schema: &Value, tag: &str, name: &str) -> JsonObject {
    let mut out = schema["oneOf"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["properties"][tag]["const"] == name)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_else(|| panic!("the {tag} schema has no variant {name:?}"));
    if let Some(defs) = schema.get("$defs") {
        out.insert("$defs".into(), defs.clone());
    }
    out
}

/// Keywords whose value is a map of subschemas, one subschema, or a list of subschemas.
const SCHEMA_MAPS: [&str; 4] = ["properties", "patternProperties", "$defs", "definitions"];
const SCHEMA_ONES: [&str; 11] = [
    "items",
    "additionalProperties",
    "not",
    "contains",
    "propertyNames",
    "if",
    "then",
    "else",
    "unevaluatedProperties",
    "unevaluatedItems",
    "additionalItems",
];
const SCHEMA_LISTS: [&str; 4] = ["allOf", "anyOf", "oneOf", "prefixItems"];

/// Rewrites every boolean subschema as an object (`true` as `{}`, `false` as `{"not": {}}`), since some clients,
/// such as the official TypeScript SDK, accept only object schemas, and drops every `format` keyword (`uint32` and
/// so on), which that SDK's validator does not know and warns about. Values such as `const` or `default` are kept,
/// and so are `minimum` and `maximum`.
fn normalise(schema: &mut Value) {
    if let Value::Bool(b) = schema {
        *schema = if *b { json!({}) } else { json!({"not": {}}) };
    }
    let Value::Object(o) = schema else { return };
    o.remove("format");
    for (key, value) in o.iter_mut() {
        if SCHEMA_MAPS.contains(&key.as_str()) {
            value
                .as_object_mut()
                .into_iter()
                .flatten()
                .for_each(|(_, v)| normalise(v));
        } else if SCHEMA_LISTS.contains(&key.as_str()) || (key == "items" && value.is_array()) {
            value
                .as_array_mut()
                .into_iter()
                .flatten()
                .for_each(normalise);
        } else if SCHEMA_ONES.contains(&key.as_str()) {
            normalise(value);
        }
    }
}

/// Adds the `$defs` names referenced anywhere in `value` to `out`.
fn refs(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(o) => {
            if let Some(Value::String(r)) = o.get("$ref") {
                out.insert(r.trim_start_matches("#/$defs/").to_string());
            }
            o.values().for_each(|v| refs(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| refs(v, out)),
        _ => {}
    }
}

/// Keeps only the `$defs` the schema references, directly or through other definitions, and normalises it.
fn finish(mut schema: JsonObject) -> JsonObject {
    let defs = match schema.remove("$defs") {
        Some(Value::Object(defs)) => defs,
        _ => JsonObject::new(),
    };
    let mut used = BTreeSet::new();
    refs(&Value::Object(schema.clone()), &mut used);
    loop {
        let before = used.len();
        for name in used.clone() {
            if let Some(def) = defs.get(&name) {
                refs(def, &mut used);
            }
        }
        if used.len() == before {
            break;
        }
    }
    let kept: JsonObject = defs.into_iter().filter(|(k, _)| used.contains(k)).collect();
    if !kept.is_empty() {
        schema.insert("$defs".into(), Value::Object(kept));
    }
    let mut value = Value::Object(schema);
    normalise(&mut value);
    match value {
        Value::Object(o) => o,
        _ => unreachable!("an object schema stays an object"),
    }
}

/// The output schema for a tool answering with response `answer`: its properties, and either its required fields or
/// an `AgentError`, so the structured content of a tool error conforms too.
fn output(responses: &Value, error: &Value, answer: &str) -> JsonObject {
    let response = variant(responses, "response", answer);
    let mut defs = match response.get("$defs") {
        Some(Value::Object(d)) => d.clone(),
        _ => JsonObject::new(),
    };
    let mut error = error.as_object().cloned().unwrap_or_default();
    error.remove("$schema");
    if let Some(Value::Object(d)) = error.remove("$defs") {
        defs.extend(d);
    }
    defs.insert("AgentError".into(), Value::Object(error));
    let schema = json!({
        "type": "object",
        "$defs": defs,
        "properties": response.get("properties").cloned().unwrap_or(json!({})),
        "anyOf": [
            {"required": response.get("required").cloned().unwrap_or(json!([]))},
            {"$ref": "#/$defs/AgentError"},
        ],
    });
    finish(schema.as_object().cloned().unwrap_or_default())
}

fn insert_opt_schema<T: schemars::JsonSchema>(
    input: &mut JsonObject,
    key: &str,
    description: &str,
) {
    let mut sub = serde_json::to_value(schemars::schema_for!(Option<T>))
        .expect("a schema is JSON")
        .as_object()
        .cloned()
        .unwrap_or_default();
    sub.remove("$schema");
    if let Some(Value::Object(d)) = sub.remove("$defs")
        && let Some(defs) = input
            .entry("$defs")
            .or_insert_with(|| Value::Object(JsonObject::new()))
            .as_object_mut()
    {
        defs.extend(d);
    }
    sub.insert("description".into(), Value::String(description.into()));
    if let Some(Value::Object(props)) = input.get_mut("properties") {
        props.insert(key.into(), Value::Object(sub));
    }
}

/// One tool per command: its description and input schema are the command's (without the `command` tag, which the
/// tool name gives), its output schema the response it answers with or an `AgentError`.
fn tools() -> Vec<Tool> {
    let to_value = |s: schemars::Schema| serde_json::to_value(s).expect("a schema is JSON");
    let commands = to_value(schemars::schema_for!(Command));
    let responses = to_value(schemars::schema_for!(Response));
    let error = to_value(schemars::schema_for!(AgentError));
    TOOLS
        .iter()
        .map(|&(name, answer)| {
            let mut input = variant(&commands, "command", name);
            let description = input
                .remove("description")
                .and_then(|d| d.as_str().map(String::from));
            if let Some(Value::Object(p)) = input.get_mut("properties") {
                p.remove("command");
                if name == "step" {
                    p.insert(
                        "max_events".into(),
                        json!({
                            "type": ["integer", "null"],
                            "minimum": 0,
                            "maximum": u32::MAX,
                            "description": "Maximum number of events to return in the answer; extra events are omitted and counted in events_omitted. Omit or pass null for no cap.",
                        }),
                    );
                }
                if name == "save" {
                    p.insert(
                        "compact".into(),
                        json!({
                            "type": ["boolean", "null"],
                            "default": false,
                            "description": "Write compact single-line JSON instead of pretty-printed JSON. Omit or pass false or null for pretty-printed JSON.",
                        }),
                    );
                }
            }
            if name == "capture" {
                insert_opt_schema::<agent::spatial3d::CaptureCamera3d>(
                    &mut input,
                    "camera_3d",
                    "Optional 3D camera override (active, bookmark, look_at, orbit, frame_ids, or sheet_4up for a 2x2 multi-view contact sheet). Omit or pass null for the session's active camera.",
                );
                insert_opt_schema::<agent::spatial3d::CapturePassArg>(
                    &mut input,
                    "pass",
                    "Optional 3D diagnostic pass (color, depth, normal, id, wireframe, clusters, detail_levels, colliders, or navmesh). Omit or pass null for color.",
                );
            }
            if let Some(Value::Array(r)) = input.get_mut("required") {
                r.retain(|f| f != "command");
            }
            Tool::new_with_raw(name, description.map(Into::into), finish(input))
                .with_raw_output_schema(Arc::new(output(&responses, &error, answer)))
        })
        .collect()
}

/// A one-line summary of a response, sent as the result's text beside the structured JSON.
fn summary(r: &Response) -> String {
    match r {
        Response::Games { games } => {
            let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
            format!("games: {}", names.join(", "))
        }
        Response::Schema { .. } => "the config schema and the default config".into(),
        Response::Opened {
            session,
            tick,
            hash,
        } => format!("{session} at tick {tick}, hash {hash}"),
        Response::Stepped {
            tick,
            hash,
            events,
            ui_rejected,
            events_omitted,
        } => {
            let count = match *events_omitted {
                0 => format!("{} events", events.len()),
                omitted => format!("{} events ({omitted} omitted)", events.len()),
            };
            match ui_rejected.len() {
                0 => format!("tick {tick}, hash {hash}, {count}"),
                n => format!("tick {tick}, hash {hash}, {count}, {n} UI actions dropped"),
            }
        }
        Response::Tick { tick, hash } => format!("tick {tick}, hash {hash}"),
        Response::State { tick, .. } => format!("the state at tick {tick}"),
        Response::Captured {
            path, description, ..
        } => {
            format!("captured {}: {description}", path.display())
        }
        Response::Saved { path, ticks } => format!("saved {ticks} ticks to {}", path.display()),
        Response::Verified { ok: true, .. } => "the replay verifies".into(),
        Response::Verified { tick, what, .. } => format!(
            "the replay diverges at tick {}: {}",
            tick.unwrap_or(0),
            what.as_deref().unwrap_or("")
        ),
        Response::Branched { report, session } => {
            let parted = match &report.first_divergence {
                Some(d) => format!("the runs part at tick {} ({})", d.tick, d.what),
                None => format!("the runs agree through tick {}", report.until),
            };
            match session {
                Some(id) => format!("{parted}; the branch is {id}"),
                None => parted,
            }
        }
        Response::Reproduced { message, .. } => message.lines().collect::<Vec<_>>().join("; "),
        Response::Tool { answer } => tool_summary(answer),
        Response::Closed => "closed".into(),
        Response::Ui { tick, widgets, .. } => {
            format!("{} widgets at tick {tick}", widgets.lines().count())
        }
        Response::Goals {
            report,
            goals,
            kept,
            ..
        } => format!(
            "{} goals, {} kept replays, report {}",
            goals.as_array().map_or(0, Vec::len),
            kept.len(),
            report.display()
        ),
        Response::Queried { summary, .. } => summary.clone(),
        Response::Inspected3d {
            tick,
            has_3d,
            picks,
            visibility,
            ..
        } => format!(
            "inspect_3d tick {tick}: has_3d={has_3d}, {} picks, {} targets",
            picks.len(),
            visibility.len()
        ),
        Response::SpatialChecked {
            tick,
            has_3d,
            ok,
            findings,
        } => format!(
            "spatial_check tick {tick}: has_3d={has_3d}, ok={ok}, {} findings",
            findings.len()
        ),
    }
}

/// A `tool` answer in a line, with the values the user changed.
fn tool_summary(answer: &agent::ToolAnswer) -> String {
    if let Some(tools) = &answer.tools {
        let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        return format!("{} saved tools: {}", names.len(), names.join(", "));
    }
    let name = answer.name.as_deref().unwrap_or("the preferences");
    let status = answer.status.and_then(|s| serde_json::to_value(s).ok());
    let status = match (status.as_ref().and_then(Value::as_str), answer.deleted) {
        (Some(status), _) => status,
        (None, true) => "deleted",
        (None, false) => return name.into(),
    };
    let edits = answer.edits.iter();
    let edits: String = edits
        .map(|e| format!(", {} from {} to {}", e.path, e.old, e.new))
        .collect();
    let applied = if answer.applied && !answer.edits.is_empty() {
        ", saved"
    } else {
        ""
    };
    let reason = answer.reason.iter().map(|why| format!(": {why}"));
    format!(
        "{name} is {status}{edits}{applied}{}",
        reason.collect::<String>()
    )
}

fn structured(r: &Response) -> Result<Value, AgentError> {
    serde_json::to_value(r).map_err(|e| AgentError {
        code: ErrorCode::Io,
        message: format!("cannot write the response as JSON: {e}"),
        valid: Vec::new(),
    })
}

/// A tool error: the text leads with the error code (`unknown_session: ...`), since some clients show agents only the
/// text, and the structured content is the error as JSON.
fn tool_error(e: &AgentError) -> CallToolResult {
    let code = serde_json::to_value(e.code).ok();
    let text = match code.as_ref().and_then(Value::as_str) {
        Some(code) => format!("{code}: {e}"),
        None => e.to_string(),
    };
    let mut result = CallToolResult::error(vec![ContentBlock::text(text)]);
    result.structured_content = serde_json::to_value(e).ok();
    result
}

/// Sends MCP progress notifications through the request's peer when it carries a progress token, and reports a
/// cancel once the request's cancellation token fires.
struct McpProgress {
    cancelled: Arc<AtomicBool>,
    notify: Option<(Peer<RoleServer>, ProgressToken, Handle)>,
}

impl McpProgress {
    fn for_request(context: &RequestContext<RoleServer>) -> McpProgress {
        let cancelled = Arc::new(AtomicBool::new(false));
        let (ct, flag) = (context.ct.clone(), cancelled.clone());
        // The token also fires once the response is sent, so this task never outlives the request.
        tokio::spawn(async move {
            ct.cancelled().await;
            flag.store(true, Ordering::SeqCst);
        });
        let notify = (context.meta.get_progress_token())
            .map(|token| (context.peer.clone(), token, Handle::current()));
        McpProgress { cancelled, notify }
    }
}

impl Progress for McpProgress {
    /// Runs on the blocking thread executing the command, so it can wait for each notification to be sent, which
    /// keeps them in order.
    fn report(&self, done: u32, total: u32) {
        if let Some((peer, token, runtime)) = &self.notify {
            let param = ProgressNotificationParam::new(token.clone(), f64::from(done))
                .with_total(f64::from(total));
            if let Err(e) = runtime.block_on(peer.notify_progress(param)) {
                // The client has gone, so nobody is waiting for the rest of the command.
                tracing::warn!("cannot send a progress notification, stopping: {e}");
                self.cancelled.store(true, Ordering::SeqCst);
            }
        }
    }

    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// The server: one engine over every registered game, shared by all calls and locked by each.
struct Linterna {
    engine: Arc<Mutex<Engine>>,
    tools: Vec<Tool>,
}

impl Linterna {
    fn new(root: &Path, registry: agent::Registry) -> Result<Linterna, AgentError> {
        let engine =
            Engine::with_root(registry, root)?.with_goals_source(crate::goals_cmd::git_source);
        Ok(Linterna {
            engine: Arc::new(Mutex::new(engine)),
            tools: tools(),
        })
    }

    /// Parses the call as the command its tool names and runs it on a blocking thread while holding the engine
    /// lock, so calls run one after another.
    async fn run(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        if !TOOLS.iter().any(|&(name, _)| name == request.name) {
            let message = format!("unknown tool {:?}", request.name);
            let names: Vec<&str> = TOOLS.iter().map(|&(name, _)| name).collect();
            return Err(ErrorData::invalid_params(message, Some(names.into())));
        }
        let mut args = request.arguments.unwrap_or_default();
        args.insert("command".into(), Value::String(request.name.to_string()));
        let cmd = match parse_command(&Value::Object(args).to_string()) {
            Ok(cmd) => cmd,
            Err(e) => return Ok(tool_error(&e)),
        };
        let progress = McpProgress::for_request(&context);
        let mut engine = self.engine.clone().lock_owned().await;
        // A call cancelled while it waited for the engine must not run once it gets it.
        if context.ct.is_cancelled() {
            let error = AgentError {
                code: ErrorCode::Cancelled,
                message: "cancelled before it started".into(),
                valid: Vec::new(),
            };
            return Ok(tool_error(&error));
        }
        let result = tokio::task::spawn_blocking(move || engine.execute(cmd, &progress))
            .await
            .map_err(|e| ErrorData::internal_error(format!("the command failed: {e}"), None))?;
        let answer = result.and_then(|r| structured(&r).map(|v| (summary(&r), v)));
        Ok(match answer {
            Ok((text, value)) => {
                let mut out = CallToolResult::success(vec![ContentBlock::text(text)]);
                out.structured_content = Some(value);
                out
            }
            Err(e) => tool_error(&e),
        })
    }
}

/// Static lists return all items in a single page and never issue a cursor.
fn check_static_cursor(request: Option<PaginatedRequestParams>) -> Result<(), ErrorData> {
    if request.is_some_and(|params| params.cursor.is_some()) {
        return Err(ErrorData::invalid_params("Invalid cursor", None));
    }
    Ok(())
}

impl ServerHandler for Linterna {
    fn get_info(&self) -> ServerConfig {
        let info = Implementation::new("linterna", env!("CARGO_PKG_VERSION"));
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .enable_prompts()
            .build();
        ServerConfig::new(capabilities)
            .with_server_info(info)
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_resources(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        check_static_cursor(request)?;
        let guide = Resource::new(GUIDE_URI, "agent-interface")
            .with_title("The Linterna agent interface")
            .with_description("The agent commands, replay and capture workflows, and examples.")
            .with_mime_type(GUIDE_MIME_TYPE)
            .with_size(GUIDE.len() as u64);
        Ok(ListResourcesResult::with_all_items(vec![guide]))
    }

    async fn list_resource_templates(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        check_static_cursor(request)?;
        Ok(ListResourceTemplatesResult::default())
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        if request.uri != GUIDE_URI {
            return Err(ErrorData::resource_not_found(
                "Resource not found",
                Some(json!({ "uri": request.uri })),
            ));
        }
        let guide = ResourceContents::text(GUIDE, GUIDE_URI).with_mime_type(GUIDE_MIME_TYPE);
        Ok(ReadResourceResult::new(vec![guide]).into())
    }

    async fn list_prompts(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        check_static_cursor(request)?;
        let prompt =
            Prompt::new(START_PROMPT, Some(START_DESCRIPTION), None).with_title("Getting started");
        Ok(ListPromptsResult::with_all_items(vec![prompt]))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        if request.name != START_PROMPT {
            return Err(ErrorData::invalid_params("Unknown prompt", None));
        }
        if request.arguments.is_some_and(|args| !args.is_empty()) {
            return Err(ErrorData::invalid_params(
                "The getting-started prompt takes no arguments",
                None,
            ));
        }
        let message = PromptMessage::new_text(Role::User, START_MESSAGE);
        Ok(GetPromptResult::new(vec![message])
            .with_description(START_DESCRIPTION)
            .into())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools.clone()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.run(request, context).await.map(CallToolResponse::from)
    }
}

/// Serves MCP on stdin and stdout until the client disconnects, with command files kept inside `root`.
pub fn run_mcp(root: &Path) -> anyhow::Result<()> {
    run_mcp_with_registry(root, crate::registry::agent_registry())
}

pub(crate) fn run_mcp_with_registry(root: &Path, registry: agent::Registry) -> anyhow::Result<()> {
    let server = Linterna::new(root, registry)?;
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_max_level(tracing_subscriber::filter::LevelFilter::WARN)
        .init();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(async {
        let service = server
            .serve((tokio::io::stdin(), tokio::io::stdout()))
            .await?;
        service.waiting().await?;
        anyhow::Ok(())
    });
    // A step still running on a blocking thread must not keep the process alive after the client has gone.
    runtime.shutdown_timeout(std::time::Duration::from_millis(100));
    result
}
