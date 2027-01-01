//! Authenticated DayPlan CLI built on `foundry-client`.
//!
//! Uses the exact same `/api/v1/*` endpoints and scoped authorization as the web app.

#![allow(clippy::print_stdout, clippy::print_stderr, reason = "CLI output")]

use std::env;
use std::process::ExitCode;
use std::time::Duration;

use foundry_client::{
    CredentialStore, DevicePollResponse, FoundryClient, StoredCredential, generate_pkce_pair,
};
use reqwest::Method;
use serde_json::{Value, json};

const APP_SLUG: &str = "dayplan";
const DEFAULT_SCOPES: &[&str] = &["tasks:read", "tasks:write", "settings:read"];

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }
    let res = run(&args).await;
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("dayplan: error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!(
        "DayPlan CLI (built on FoundryKit)\n\
         \n\
         Usage:\n\
         \tdayplan login [--server URL] [--headless] [--label NAME] [--scopes s1,s2]\n\
         \tdayplan status [--server URL] [--json]\n\
         \tdayplan logout [--server URL]\n\
         \tdayplan plan [--date YYYY-MM-DD] [--days N] [--json]\n\
         \tdayplan tasks list [--json]\n\
         \tdayplan tasks add <id> <title> --date YYYY-MM-DD [--notes TEXT] [--json]\n\
         \tdayplan tasks edit <id> [--title TITLE] [--notes TEXT] [--json]\n\
         \tdayplan tasks complete <id> [--json]\n\
         \tdayplan tasks reopen <id> [--json]\n\
         \tdayplan tasks reschedule <id> --date YYYY-MM-DD [--json]\n\
         \tdayplan tasks delete <id> [--json]\n\
         \tdayplan history [--limit N] [--offset N] [--json]"
    );
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn default_server_url(args: &[String]) -> String {
    flag_value(args, "--server")
        .or_else(|| env::var("DAYPLAN_SERVER_URL").ok())
        .unwrap_or_else(|| "http://127.0.0.1:8080".to_owned())
}

fn cred_store() -> CredentialStore {
    let path = env::var_os("DAYPLAN_CRED_FILE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| CredentialStore::default_path(APP_SLUG));
    CredentialStore::new(APP_SLUG, path, env::var_os("DAYPLAN_CRED_FILE").is_none())
}

async fn run(args: &[String]) -> Result<(), String> {
    let server_url = default_server_url(args);
    let as_json = has_flag(args, "--json");
    let store = cred_store();

    match args[0].as_str() {
        "login" => cmd_login(&server_url, args, &store).await,
        "logout" => {
            store.clear(&server_url);
            println!("Logged out from {server_url}");
            Ok(())
        }
        "status" => {
            let cred = store.load(&server_url)?;
            match cred {
                Some(c) => {
                    if as_json {
                        println!(
                            "{}",
                            json!({
                                "authenticated": true,
                                "server_url": c.server_url,
                                "cli_id": c.cli_id,
                                "scopes": c.scopes
                            })
                        );
                    } else {
                        println!(
                            "Authenticated to {} (cli_id={}, scopes={})",
                            c.server_url,
                            c.cli_id,
                            c.scopes.join(",")
                        );
                    }
                    Ok(())
                }
                None => {
                    if as_json {
                        println!(
                            "{}",
                            json!({ "authenticated": false, "server_url": server_url })
                        );
                    } else {
                        println!("Not logged in to {server_url}");
                    }
                    Ok(())
                }
            }
        }
        "plan" => {
            let client = authed_client(&store, &server_url)?;
            let mut path = "/api/v1/plan".to_owned();
            let mut params = Vec::new();
            if let Some(d) = flag_value(args, "--date") {
                params.push(format!("start={d}"));
            }
            if let Some(n) = flag_value(args, "--days") {
                params.push(format!("days={n}"));
            }
            if !params.is_empty() {
                path.push('?');
                path.push_str(&params.join("&"));
            }
            let (status, text) = client.request_json(Method::GET, &path, None).await?;
            handle_response(status, &text, as_json, print_plan)
        }
        "history" => {
            let client = authed_client(&store, &server_url)?;
            let limit = flag_value(args, "--limit").unwrap_or_else(|| "50".to_owned());
            let offset = flag_value(args, "--offset").unwrap_or_else(|| "0".to_owned());
            let path = format!("/api/v1/history?limit={limit}&offset={offset}");
            let (status, text) = client.request_json(Method::GET, &path, None).await?;
            handle_response(status, &text, as_json, print_history)
        }
        "tasks" => cmd_tasks(&store, &server_url, &args[1..], as_json).await,
        other => Err(format!("unknown command '{other}' (try --help)")),
    }
}

async fn cmd_login(
    server_url: &str,
    args: &[String],
    store: &CredentialStore,
) -> Result<(), String> {
    let label = flag_value(args, "--label").unwrap_or_else(|| "dayplan-cli".to_owned());
    let scopes: Vec<String> = flag_value(args, "--scopes")
        .map(|s| s.split(',').map(|x| x.trim().to_owned()).collect())
        .unwrap_or_else(|| DEFAULT_SCOPES.iter().map(|s| (*s).to_owned()).collect());
    let client = FoundryClient::new(server_url, None)?;

    if has_flag(args, "--headless") {
        let started = client.device_start(&label, &scopes).await?;
        println!(
            "Approve this CLI in your browser under Settings -> Security -> CLI Device Approvals:\n\
             \n  User code: {}\n  Server:    {server_url}\n  Expires:   {}s\n",
            started.user_code, started.expires_in_secs
        );
        let interval = Duration::from_secs(started.interval_secs.max(1));
        loop {
            tokio::time::sleep(interval).await;
            match client.device_poll(&started.device_code).await? {
                DevicePollResponse::AuthorizationPending => {}
                DevicePollResponse::AccessDenied => return Err("authorization denied".to_owned()),
                DevicePollResponse::ExpiredToken => return Err("device code expired".to_owned()),
                DevicePollResponse::Approved {
                    cli_id,
                    token,
                    scopes,
                } => {
                    let backend = store.save(&StoredCredential {
                        server_url: server_url.to_owned(),
                        cli_id: cli_id.clone(),
                        token,
                        scopes,
                    })?;
                    println!("Logged in (cli_id={cli_id}, stored via {backend})");
                    return Ok(());
                }
            }
        }
    }

    let (verifier, challenge) = generate_pkce_pair()?;
    let code = client.pkce_start(&challenge, &label, &scopes).await?;
    println!(
        "Browser PKCE login started:\n\
         \n  Code:   {code}\n  Server: {server_url}\n\
         Approve it via POST /api/v1/auth/pkce/approve in your signed-in browser, then press Enter."
    );
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    let tok = client.pkce_exchange(&code, &verifier).await?;
    let backend = store.save(&StoredCredential {
        server_url: server_url.to_owned(),
        cli_id: tok.cli_id.clone(),
        token: tok.token,
        scopes: tok.scopes,
    })?;
    println!("Logged in (cli_id={}, stored via {backend})", tok.cli_id);
    Ok(())
}

async fn cmd_tasks(
    store: &CredentialStore,
    server_url: &str,
    args: &[String],
    as_json: bool,
) -> Result<(), String> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(
            "missing tasks subcommand (list|add|edit|complete|reopen|reschedule|delete)".to_owned(),
        );
    };
    let client = authed_client(store, server_url)?;
    match sub {
        "list" => {
            let (st, txt) = client
                .request_json(Method::GET, "/api/v1/tasks", None)
                .await?;
            handle_response(st, &txt, as_json, print_tasks_list)
        }
        "add" => {
            let id = args.get(1).ok_or("missing task id")?;
            let title = args.get(2).ok_or("missing task title")?;
            let date = flag_value(args, "--date").ok_or("missing --date YYYY-MM-DD")?;
            let mut body = json!({ "id": id, "title": title, "date": date });
            if let Some(notes) = flag_value(args, "--notes") {
                body["notes"] = Value::String(notes);
            }
            let (st, txt) = client
                .request_json(Method::POST, "/api/v1/tasks", Some(&body))
                .await?;
            handle_response(st, &txt, as_json, print_mutation)
        }
        "edit" => {
            let id = args.get(1).ok_or("missing task id")?;
            let mut body = serde_json::Map::new();
            if let Some(title) = flag_value(args, "--title") {
                body.insert("title".to_owned(), Value::String(title));
            }
            if let Some(notes) = flag_value(args, "--notes") {
                body.insert("notes".to_owned(), Value::String(notes));
            }
            let val = Value::Object(body);
            let path = format!("/api/v1/tasks/{id}");
            let (st, txt) = client
                .request_json(Method::PATCH, &path, Some(&val))
                .await?;
            handle_response(st, &txt, as_json, print_mutation)
        }
        "complete" => {
            let id = args.get(1).ok_or("missing task id")?;
            let path = format!("/api/v1/tasks/{id}/complete");
            let (st, txt) = client.request_json(Method::POST, &path, None).await?;
            handle_response(st, &txt, as_json, print_mutation)
        }
        "reopen" => {
            let id = args.get(1).ok_or("missing task id")?;
            let path = format!("/api/v1/tasks/{id}/reopen");
            let (st, txt) = client.request_json(Method::POST, &path, None).await?;
            handle_response(st, &txt, as_json, print_mutation)
        }
        "reschedule" => {
            let id = args.get(1).ok_or("missing task id")?;
            let date = flag_value(args, "--date").ok_or("missing --date YYYY-MM-DD")?;
            let body = json!({ "date": date });
            let path = format!("/api/v1/tasks/{id}/reschedule");
            let (st, txt) = client
                .request_json(Method::POST, &path, Some(&body))
                .await?;
            handle_response(st, &txt, as_json, print_mutation)
        }
        "delete" => {
            let id = args.get(1).ok_or("missing task id")?;
            let path = format!("/api/v1/tasks/{id}");
            let (st, txt) = client.request_json(Method::DELETE, &path, None).await?;
            handle_response(st, &txt, as_json, print_mutation)
        }
        other => Err(format!("unknown tasks subcommand '{other}'")),
    }
}

fn authed_client(store: &CredentialStore, server_url: &str) -> Result<FoundryClient, String> {
    let token = env::var("DAYPLAN_API_TOKEN")
        .ok()
        .or_else(|| store.load(server_url).ok().flatten().map(|c| c.token));
    let Some(token) = token else {
        return Err("not logged in; run `dayplan login` or set DAYPLAN_API_TOKEN".to_owned());
    };
    FoundryClient::new(server_url, Some(token))
}

fn handle_response(
    status: u16,
    text: &str,
    as_json: bool,
    human: fn(&Value),
) -> Result<(), String> {
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}: {text}"));
    }
    let val: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&val).unwrap_or_else(|_| text.to_owned())
        );
    } else {
        human(&val);
    }
    Ok(())
}

fn print_plan(val: &Value) {
    let Some(days) = val.get("days").and_then(Value::as_array) else {
        println!("{val}");
        return;
    };
    for day in days {
        let date = day.get("date").and_then(Value::as_str).unwrap_or("?");
        let is_today = day
            .get("is_today")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        println!("{}{}", date, if is_today { " (today)" } else { "" });
        if let Some(tasks) = day.get("tasks").and_then(Value::as_array) {
            if tasks.is_empty() {
                println!("  (no tasks)");
            }
            for t in tasks {
                let done = t.get("completed").and_then(Value::as_bool).unwrap_or(false);
                let mark = if done { "[x]" } else { "[ ]" };
                let id = t.get("id").and_then(Value::as_str).unwrap_or("");
                let title = t.get("title").and_then(Value::as_str).unwrap_or("");
                println!("  {mark} {title} ({id})");
            }
        }
    }
}

fn print_tasks_list(val: &Value) {
    let Some(tasks) = val.get("tasks").and_then(Value::as_array) else {
        println!("{val}");
        return;
    };
    for t in tasks {
        let done = t.get("completed_at").is_some_and(|v| !v.is_null());
        let mark = if done { "[x]" } else { "[ ]" };
        let id = t.get("id").and_then(Value::as_str).unwrap_or("");
        let title = t.get("title").and_then(Value::as_str).unwrap_or("");
        let sched = t
            .get("scheduled_date")
            .and_then(Value::as_str)
            .unwrap_or("");
        println!("{mark} {sched}  {title} ({id})");
    }
}

fn print_history(val: &Value) {
    let Some(items) = val.get("items").and_then(Value::as_array) else {
        println!("{val}");
        return;
    };
    for t in items {
        let id = t.get("id").and_then(Value::as_str).unwrap_or("");
        let title = t.get("title").and_then(Value::as_str).unwrap_or("");
        let done = t.get("completed_at").and_then(Value::as_str).unwrap_or("");
        println!("[x] {done}  {title} ({id})");
    }
}

fn print_mutation(val: &Value) {
    let rev = val.get("revision").and_then(Value::as_u64).unwrap_or(0);
    let changed = val.get("changed").and_then(Value::as_bool).unwrap_or(false);
    let id = val.get("task_id").and_then(Value::as_str).unwrap_or("-");
    println!("ok (task={id}, changed={changed}, revision={rev})");
}
