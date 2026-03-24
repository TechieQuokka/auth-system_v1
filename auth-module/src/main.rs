use sdk::ModuleBuilder;
use sdk::message::LogLevel;
use serde_json::json;
use postgres::{Client, NoTls};
use uuid::Uuid;
use chrono::{DateTime, Utc};
use std::sync::{Mutex, OnceLock};

static DB: OnceLock<Mutex<Client>> = OnceLock::new();

fn db() -> Result<std::sync::MutexGuard<'static, Client>, String> {
    DB.get()
        .ok_or("db not initialized".to_string())?
        .lock()
        .map_err(|_| "db lock poisoned".to_string())
}

fn main() {
    ModuleBuilder::new("auth")
        .on_init(|ctx, config| {
            let db_url = config["database_url"]
                .as_str()
                .ok_or("missing database_url in config")?
                .to_string();

            let mut client = Client::connect(&db_url, NoTls)
                .map_err(|e| format!("db connect failed: {}", e))?;

            client.execute(
                "CREATE TABLE IF NOT EXISTS users (
                    id         UUID PRIMARY KEY,
                    username   TEXT UNIQUE NOT NULL,
                    password   TEXT NOT NULL,
                    created_at TIMESTAMPTZ DEFAULT NOW()
                )",
                &[],
            ).map_err(|e| format!("create table failed: {}", e))?;

            DB.set(Mutex::new(client))
                .map_err(|_| "db already initialized".to_string())?;

            ctx.bus_subscribe("auth.#");
            ctx.log(LogLevel::Info, "auth module initialized");
            Ok(())
        })
        .on_command("register", |_ctx, _id, payload| {
            let username = payload["username"].as_str()
                .ok_or("missing username")?
                .to_string();
            let password = payload["password"].as_str()
                .ok_or("missing password")?
                .to_string();

            if username.len() < 4 {
                return Err("username must be at least 4 characters".to_string());
            }
            if password.len() < 4 {
                return Err("password must be at least 4 characters".to_string());
            }

            let id = Uuid::new_v4();
            let mut client = db()?;

            client.execute(
                "INSERT INTO users (id, username, password) VALUES ($1, $2, $3)",
                &[&id, &username, &password],
            ).map_err(|e| {
                if let Some(db_err) = e.as_db_error() {
                    if *db_err.code() == postgres::error::SqlState::UNIQUE_VIOLATION {
                        return "username already exists".to_string();
                    }
                }
                format!("db error: {}", e)
            })?;

            Ok(json!({ "id": id.to_string(), "username": username }))
        })
        .on_command("login", |_ctx, _id, payload| {
            let username = payload["username"].as_str()
                .ok_or("missing username")?
                .to_string();
            let password = payload["password"].as_str()
                .ok_or("missing password")?
                .to_string();

            if username.len() < 4 {
                return Err("username must be at least 4 characters".to_string());
            }
            if password.len() < 4 {
                return Err("password must be at least 4 characters".to_string());
            }

            let mut client = db()?;

            let row = client.query_opt(
                "SELECT id, username FROM users WHERE username = $1 AND password = $2",
                &[&username, &password],
            ).map_err(|e| format!("db error: {}", e))?;

            let row = row.ok_or("invalid username or password")?;

            let id: Uuid = row.get(0);
            let username: String = row.get(1);

            Ok(json!({ "id": id.to_string(), "username": username }))
        })
        .on_command("help", |_ctx, _id, _payload| {
            Ok(json!([
                { "command": "register", "args": "<username> <password>",           "description": "create a new account" },
                { "command": "login",    "args": "<username> <password>",           "description": "login with credentials" },
                { "command": "passwd",   "args": "<username> <old_pw> <new_pw>",    "description": "change password" },
                { "command": "check",    "args": "<username>",                      "description": "check if username exists" },
                { "command": "list",     "args": "[--start <datetime>] [--end <datetime>]", "description": "list users" },
                { "command": "help",     "args": "",                                "description": "show this help" }
            ]))
        })
        .on_command("passwd", |_ctx, _id, payload| {
            let username = payload["username"].as_str()
                .ok_or("missing username")?
                .to_string();
            let old_password = payload["old_password"].as_str()
                .ok_or("missing old_password")?
                .to_string();
            let new_password = payload["new_password"].as_str()
                .ok_or("missing new_password")?
                .to_string();

            if new_password.len() < 4 {
                return Err("password must be at least 4 characters".to_string());
            }

            let mut client = db()?;

            let n = client.execute(
                "UPDATE users SET password = $1 WHERE username = $2 AND password = $3",
                &[&new_password, &username, &old_password],
            ).map_err(|e| format!("db error: {}", e))?;

            if n == 0 {
                return Err("invalid username or password".to_string());
            }

            Ok(json!({ "username": username }))
        })
        .on_command("check", |_ctx, _id, payload| {
            let username = payload["username"].as_str()
                .ok_or("missing username")?
                .to_string();

            let mut client = db()?;

            let row = client.query_one(
                "SELECT COUNT(*) FROM users WHERE username = $1",
                &[&username],
            ).map_err(|e| format!("db error: {}", e))?;

            let count: i64 = row.get(0);

            Ok(json!({ "exists": count > 0 }))
        })
        .on_command("list", |_ctx, _id, payload| {
            let from = payload["start"].as_str()
                .map(|s| s.parse::<DateTime<Utc>>().map_err(|_| "invalid start format".to_string()))
                .transpose()?;
            let to = payload["end"].as_str()
                .map(|s| s.parse::<DateTime<Utc>>().map_err(|_| "invalid end format".to_string()))
                .transpose()?;

            let mut client = db()?;

            let rows = match (&from, &to) {
                (Some(f), Some(t)) => client.query(
                    "SELECT id, username, created_at FROM users
                     WHERE created_at >= $1 AND created_at <= $2
                     ORDER BY created_at DESC",
                    &[f, t],
                ),
                (Some(f), None) => client.query(
                    "SELECT id, username, created_at FROM users
                     WHERE created_at >= $1
                     ORDER BY created_at DESC",
                    &[f],
                ),
                (None, Some(t)) => client.query(
                    "SELECT id, username, created_at FROM users
                     WHERE created_at <= $1
                     ORDER BY created_at DESC",
                    &[t],
                ),
                (None, None) => client.query(
                    "SELECT id, username, created_at FROM users ORDER BY created_at DESC",
                    &[],
                ),
            }.map_err(|e| format!("db error: {}", e))?;

            let users: Vec<serde_json::Value> = rows.iter().map(|row| {
                let id: Uuid = row.get(0);
                let username: String = row.get(1);
                let created_at: DateTime<Utc> = row.get(2);
                json!({
                    "id": id.to_string(),
                    "username": username,
                    "created_at": created_at.to_rfc3339()
                })
            }).collect();

            Ok(json!(users))
        })
        .on_shutdown(|ctx| {
            ctx.log(LogLevel::Info, "auth module shutting down");
        })
        .run()
}
