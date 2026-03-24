use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Config {
    bin: String,
    db: String,
}

fn load_config() -> Config {
    let content = std::fs::read_to_string(".auth.toml").unwrap_or_else(|_| {
        eprintln!("error: .auth.toml not found");
        std::process::exit(1);
    });
    toml::from_str(&content).unwrap_or_else(|e| {
        eprintln!("error: invalid .auth.toml: {}", e);
        std::process::exit(1);
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let config = load_config();

    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");

    let payload = match cmd {
        "register" => {
            json!({"cmd":"command","id":"1","from":"cli","action":"register",
                   "username": args.get(1).cloned().unwrap_or_default(),
                   "password": args.get(2).cloned().unwrap_or_default()})
        }
        "login" => {
            json!({"cmd":"command","id":"1","from":"cli","action":"login",
                   "username": args.get(1).cloned().unwrap_or_default(),
                   "password": args.get(2).cloned().unwrap_or_default()})
        }
        "check" => {
            json!({"cmd":"command","id":"1","from":"cli","action":"check",
                   "username": args.get(1).cloned().unwrap_or_default()})
        }
        "passwd" => {
            json!({"cmd":"command","id":"1","from":"cli","action":"passwd",
                   "username":     args.get(1).cloned().unwrap_or_default(),
                   "old_password": args.get(2).cloned().unwrap_or_default(),
                   "new_password": args.get(3).cloned().unwrap_or_default()})
        }
        "list" => {
            let mut start: Option<String> = None;
            let mut end: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--start" if i + 1 < args.len() => { start = Some(args[i + 1].clone()); i += 2; }
                    "--end"   if i + 1 < args.len() => { end   = Some(args[i + 1].clone()); i += 2; }
                    _ => { i += 1; }
                }
            }
            let mut p = json!({"cmd":"command","id":"1","from":"cli","action":"list"});
            if let Some(s) = start { p["start"] = json!(s); }
            if let Some(e) = end   { p["end"]   = json!(e); }
            p
        }
        "help" | "-h" | "--help" => {
            json!({"cmd":"command","id":"1","from":"cli","action":"help"})
        }
        other => {
            eprintln!("unknown command: {}", other);
            std::process::exit(1);
        }
    };

    let mut child = Command::new(&config.bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap_or_else(|e| {
            eprintln!("error: failed to spawn '{}': {}", config.bin, e);
            std::process::exit(1);
        });

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();

    // Init
    writeln!(stdin, "{}", json!({"cmd":"init","module_name":"auth","config":{"database_url": config.db}})).unwrap();

    // Wait for init_complete
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap() == 0 {
            eprintln!("error: module exited during init");
            std::process::exit(1);
        }
        let msg: Value = serde_json::from_str(line.trim()).unwrap_or(Value::Null);
        match msg["type"].as_str() {
            Some("init_complete") => break,
            Some("log") => print_log(&msg),
            _ => {}
        }
    }

    // Send command
    writeln!(stdin, "{}", payload).unwrap();

    // Read until response or error
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap() == 0 { break; }
        let msg: Value = serde_json::from_str(line.trim()).unwrap_or(Value::Null);
        match msg["type"].as_str() {
            Some("ack") => {}
            Some("log") => print_log(&msg),
            Some("response") => {
                println!("{}", serde_json::to_string_pretty(&msg["data"]).unwrap_or_default());
                break;
            }
            Some("error") => {
                eprintln!("error [{}]: {}",
                    msg["code"].as_str().unwrap_or(""),
                    msg["message"].as_str().unwrap_or(""));
                let _ = child.kill();
                std::process::exit(1);
            }
            _ => {}
        }
    }

    let _ = writeln!(stdin, "{}", json!({"cmd":"shutdown","force":false,"timeout":0}));
    let _ = child.wait();
}

fn print_log(msg: &Value) {
    eprintln!("[{}] {}",
        msg["level"].as_str().unwrap_or("log"),
        msg["message"].as_str().unwrap_or(""));
}
