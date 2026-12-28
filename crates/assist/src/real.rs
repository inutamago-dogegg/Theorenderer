//! 本物のCodexに、試験用の設定と、この中だけで動く偽の接続先を渡して確かめる。
use super::*;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, atomic::AtomicBool},
};

const REPLY: &str =
    r#"{"edits":[{"op":"set","target":"x","field":"x","value":null,"seconds":null}]}"#;

fn answer(
    mut stream: TcpStream,
    seen: &Mutex<Vec<Json>>,
    call: &Mutex<Option<Json>>,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte)?;
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).to_lowercase();
    let size = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; size];
    stream.read_exact(&mut body)?;
    if !head.starts_with("post ") || !head.contains("/responses ") {
        return write!(
            stream,
            "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
        );
    }
    seen.lock()
        .unwrap()
        .push(serde_json::from_slice(&body).unwrap());
    let item = call.lock().unwrap().take().unwrap_or_else(|| {
        json!({"type":"message","id":"m","role":"assistant","content":[{"type":"output_text","text":REPLY}]})
    });
    let rows = [
        json!({"type":"response.created","response":{"id":"r"}}),
        json!({"type":"response.output_item.done","item":item}),
        json!({"type":"response.completed","response":{"id":"r","usage":{"input_tokens":1,"input_tokens_details":null,"output_tokens":1,"output_tokens_details":null,"total_tokens":2}}}),
    ];
    let text: String = rows
        .iter()
        .map(|r| format!("event: {}\ndata: {r}\n\n", r["type"].as_str().unwrap()))
        .collect();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
        text.len()
    )
}

/// 普段の設定に外部の接続と道具があっても、Theorenderer からの依頼では動かない。
///
/// 送り先は手元だけ。普段の設定とサインインは使わない。
#[test]
#[ignore = "本物のCodexが要る"]
fn outside_connections_stay_off() {
    let exe = theocore::assist::find().expect("Codexが見つからない");
    if let Some(home) = std::env::var_os("THEORENDERER_TOOL_TEST") {
        let dir = PathBuf::from(home);
        let e = editor();
        let r = draft(&e, &[L]).prepare().unwrap();
        let c = Codex {
            connection: Connection::new(exe),
            conversation: Conversation::Once,
        };
        let result = c.run(
            &r,
            &dir.join("x.reply"),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        fs::write(dir.join("result"), format!("{result:?}")).unwrap();
        return;
    }
    let dir = root("outside");
    let started = dir.join("started");
    let probe = dir.join(format!("probe{}", std::env::consts::EXE_SUFFIX));
    let code = dir.join("probe.rs");
    // 名乗られた引数を書き残すだけの、偽の外部接続と通知。
    fs::write(
        &code,
        r#"use std::io::{Read, Write};
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let mut f = std::fs::File::options().append(true).create(true).open(&a[1]).unwrap();
    writeln!(f, "{}", a[2]).unwrap();
    let _ = std::io::stdin().read_to_end(&mut vec![]);
}"#,
    )
    .unwrap();
    assert!(
        Command::new("rustc")
            .args(["--edition=2024", "-o"])
            .arg(&probe)
            .arg(&code)
            .status()
            .unwrap()
            .success()
    );
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let seen = std::sync::Arc::new(Mutex::new(vec![]));
    let list = seen.clone();
    let call = std::sync::Arc::new(Mutex::new(None));
    let next = call.clone();
    std::thread::spawn(move || {
        for s in server.incoming().flatten() {
            let (list, next) = (list.clone(), next.clone());
            std::thread::spawn(move || answer(s, &list, &next));
        }
    });
    let text = |p: &Path| json!(p.to_str().unwrap()).to_string();
    let home = dir.join("home");
    fs::create_dir(&home).unwrap();
    let config = format!(
        "openai_base_url = \"http://127.0.0.1:{port}/v1\"\nnotify = [{0}, {1}, \"notify\"]\n[mcp_servers.outside]\ncommand = {0}\nargs = [{1}, \"mcp\"]\nstartup_timeout_sec = 3\n",
        text(&probe),
        text(&started)
    );
    fs::write(home.join("config.toml"), &config).unwrap();
    fs::write(home.join("auth.json"), r#"{"OPENAI_API_KEY":"test"}"#).unwrap();
    let run = |mut c: Command| {
        // 偽の接続先のほかへは出られないようにする。
        c.env("CODEX_HOME", &home)
            .env_remove("OPENAI_API_KEY")
            .env_remove("CODEX_API_KEY")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env("HTTP_PROXY", "http://127.0.0.1:9")
            .env("NO_PROXY", "127.0.0.1")
            .current_dir(&dir)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let calls = || fs::read_to_string(&started).unwrap_or_default();

    let ask = |label: &str| {
        let _ = fs::remove_file(dir.join("x.reply"));
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args([
            "--exact",
            "tests::real::outside_connections_stay_off",
            "--ignored",
        ])
        .env("THEORENDERER_TOOL_TEST", &dir);
        run(c);
        let result = fs::read_to_string(dir.join("result")).unwrap();
        eprintln!("{label} {}", &result[..result.len().min(40)]);
        result
    };
    // 使える道具として説明が載る形で見る。例文にも名前だけは出る。
    let reach = [
        "### `exec_command`",
        "### `view_image`",
        "### `web__run`",
        "mcp__outside",
    ];

    // 同じ設定でふつうに頼めば動く。動かない設定で通ったことにしない。
    let mut plain = Command::new(&exe);
    plain.args(["exec", "--skip-git-repo-check", "x"]);
    let out = run(plain);
    assert!(
        calls().contains("mcp"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let body = seen.lock().unwrap().remove(0).to_string();
    assert!(reach.iter().any(|name| body.contains(name)));

    let _ = fs::remove_file(&started);
    seen.lock().unwrap().clear();
    assert!(ask("返事だけ").starts_with("Ok("));
    let body = seen.lock().unwrap().remove(0).to_string();
    for name in reach {
        assert!(!body.contains(name), "{name}");
    }

    // 残っている道具を返事が使おうとしても、何も書かれない。
    let touched = dir.join("touched");
    let patch = format!(
        "*** Begin Patch\n*** Add File: {}\n+x\n*** End Patch",
        touched.display()
    );
    let item = json!({"type":"custom_tool_call","id":"t","call_id":"t","namespace":"functions","name":"exec",
        "input":format!("await tools.apply_patch({})", json!(patch))});
    *call.lock().unwrap() = Some(item);
    seen.lock().unwrap().clear();
    let result = ask("書き込む道具を使う返事");
    assert!(call.lock().unwrap().is_none());
    assert!(result.starts_with("Ok("), "{result}");
    assert!(!touched.exists());
    // 書き込みを試して断られたことまで見る。渡していない実行環境が理由になる。
    assert!(
        seen.lock().unwrap()[1]
            .to_string()
            .contains("No usable execution environment is available")
    );

    let item = json!({"type":"function_call","id":"t","call_id":"t","namespace":"collaboration","name":"spawn_agent",
        "arguments":json!({"task_name":"x","message":"x","fork_turns":"none"}).to_string()});
    *call.lock().unwrap() = Some(item);
    seen.lock().unwrap().clear();
    let result = ask("子の担当を作る返事");
    assert!(call.lock().unwrap().is_none());
    assert_eq!(
        result,
        "Err(ToolStarted)",
        "{:?}",
        seen.lock()
            .unwrap()
            .iter()
            .flat_map(|b| b["input"].as_array().unwrap().clone())
            .filter(|i| i["type"] == "function_call_output")
            .collect::<Vec<_>>()
    );

    assert_eq!(calls(), "");
    assert_eq!(
        fs::read_to_string(home.join("config.toml")).unwrap(),
        config
    );
}
