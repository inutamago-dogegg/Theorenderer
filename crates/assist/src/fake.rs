use std::{
    env, fs,
    io::{self, BufRead, Write},
    path::Path,
    process::Command,
    thread,
    time::Duration,
};

const ID: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

fn schema() {
    fs::create_dir_all("schema/v2").unwrap();
    for (name, methods) in [
        (
            "ClientRequest",
            r#"["thread/start","thread/resume","turn/start","turn/interrupt","account/read","mcpServerStatus/list","account/rateLimits/read","config/read"]"#,
        ),
        (
            "ServerNotification",
            r#"["item/agentMessage/delta","turn/completed"]"#,
        ),
    ] {
        fs::write(
            format!("schema/{name}.json"),
            format!(r#"{{"oneOf":[{{"properties":{{"method":{{"enum":{methods}}}}}}}]}}"#),
        )
        .unwrap();
    }
    let params = r#"{"properties":{"environments":{},"dynamicTools":{},"config":{},"ephemeral":{},"approvalPolicy":{},"sandbox":{},"cwd":{},"developerInstructions":{},"model":{},"threadId":{},"excludeTurns":{}}}"#;
    for name in ["ThreadStartParams", "ThreadResumeParams"] {
        fs::write(format!("schema/v2/{name}.json"), params).unwrap();
    }
    fs::write("schema/v2/TurnStartParams.json", r#"{"properties":{"threadId":{},"input":{},"effort":{},"environments":{},"outputSchema":{}},"definitions":{"UserInput":{"oneOf":[{"properties":{"type":{"enum":["image"]},"url":{"type":"string"}}}]}}}"#).unwrap();
}

fn log(dir: &Path, line: &str) {
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("log"))
        .unwrap()
        .write_all(format!("{line}\n").as_bytes())
        .unwrap();
}

fn complete(turn: usize, status: &str, error: &str) {
    println!(
        r#"{{"method":"turn/completed","params":{{"threadId":"{ID}","turn":{{"id":"t{turn}","status":"{status}","error":{error}}}}}}}"#
    );
}

fn main() {
    let exe = env::current_exe().unwrap();
    let dir = exe.parent().unwrap();
    let args: Vec<_> = env::args().skip(1).collect();
    let mode = || fs::read_to_string(dir.join("mode")).unwrap();
    let kind = if args.get(1).is_some_and(|a| a == "generate-json-schema") {
        "schema"
    } else {
        &args[0]
    };
    log(dir, kind);
    match kind {
        "--version" if mode() == "old" => println!("codex-cli 0.169.0"),
        "--version" => println!("codex-cli 0.170.0"),
        "schema" if mode() != "old" => schema(),
        "schema" | "exec" => std::process::exit(1),
        "grandchild" => {
            fs::write(dir.join("ready"), "alive").unwrap();
            thread::sleep(Duration::from_secs(4));
            fs::write(dir.join("escaped"), "alive").unwrap();
        }
        "app-server" => serve(dir),
        _ => panic!(),
    }
}

fn serve(dir: &Path) {
    // 生きている間だけ数が進む。
    let beat = dir.join("beat");
    thread::spawn(move || {
        for n in 0_u64.. {
            let _ = fs::write(&beat, format!("{}-{n}", std::process::id()));
            thread::sleep(Duration::from_millis(100));
        }
    });
    let mut turn = 0;
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let method = line
            .split_once(r#""method":""#)
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        log(dir, method);
        let mode = fs::read_to_string(dir.join("mode")).unwrap();
        match method {
            "initialized" => continue,
            "initialize" => println!(r#"{{"id":1,"result":{{}}}}"#),
            "account/read" => println!(r#"{{"id":6,"result":{{"account":{{}}}}}}"#),
            "config/read" => println!(r#"{{"id":8,"result":{{"config":{{}},"origins":{{}}}}}}"#),
            "thread/start" | "thread/resume" => {
                assert!(line.contains(r#""sandbox":"read-only""#));
                if method == "thread/resume" {
                    assert!(line.contains(&format!(r#""threadId":"{ID}""#)));
                }
                println!(r#"{{"id":2,"result":{{"thread":{{"id":"{ID}"}}}}}}"#);
            }
            "mcpServerStatus/list" if mode == "tools" => println!(
                r#"{{"id":5,"result":{{"data":[{{"name":"test","runtimeStatus":"ready","tools":{{}}}}]}}}}"#
            ),
            "mcpServerStatus/list" => println!(r#"{{"id":5,"result":{{"data":[]}}}}"#),
            "account/rateLimits/read" => {
                println!(r#"{{"id":7,"result":{{"usedPercent":100,"resetsAt":1900000000}}}}"#)
            }
            "turn/interrupt" => {
                assert!(line.contains(&format!(r#""turnId":"t{turn}""#)));
                println!(r#"{{"id":4,"result":{{}}}}"#);
                complete(turn, "interrupted", "null");
            }
            "turn/start" => {
                turn += 1;
                fs::write(dir.join("sent"), &line).unwrap();
                println!(r#"{{"id":3,"result":{{"turn":{{"id":"t{turn}"}}}}}}"#);
                println!(r#"{{"method":"turn/started","params":{{"turn":{{"id":"t{turn}"}}}}}}"#);
                match mode.as_str() {
                    "offline" => complete(
                        turn,
                        "failed",
                        r#"{"codexErrorInfo":"httpConnectionFailed"}"#,
                    ),
                    "quota" => {
                        complete(turn, "failed", r#"{"codexErrorInfo":"usageLimitExceeded"}"#)
                    }
                    "login" => complete(turn, "failed", r#"{"codexErrorInfo":"unauthorized"}"#),
                    "tool" => println!(
                        r#"{{"method":"item/started","params":{{"item":{{"type":"commandExecution"}}}}}}"#
                    ),
                    "timeout" => continue,
                    "cut" | "wait" | "crash" => {
                        if mode != "cut" {
                            let _child = Command::new(env::current_exe().unwrap())
                                .arg("grandchild")
                                .spawn()
                                .unwrap();
                            while !dir.join("ready").exists() {
                                thread::sleep(Duration::from_millis(10));
                            }
                        }
                        for delta in ["途", "中"] {
                            println!(
                                r#"{{"method":"item/agentMessage/delta","params":{{"delta":"{delta}"}}}}"#
                            );
                        }
                        if mode == "cut" {
                            return;
                        }
                        if mode == "crash" {
                            thread::sleep(Duration::from_secs(4));
                            fs::write(dir.join("server-escaped"), "alive").unwrap();
                        }
                    }
                    _ => {
                        let answer = r#"{\"edits\":[{\"op\":\"set\",\"target\":\"m1\",\"field\":\"opacity\",\"value\":100,\"seconds\":null}]}"#;
                        let text = match mode.as_str() {
                            "contour" => r#"{\"edits\":[{\"op\":\"set\",\"target\":\"1\",\"field\":\"contour\",\"value\":[[1,1],[14,1],[1,14]],\"seconds\":null}]}"#.into(),
                            "broken" => "oops".into(),
                            "wrapped" => format!("案です\\n```json\\n{answer}\\n```\\n以上"),
                            _ => answer.to_owned(),
                        };
                        println!(
                            r#"{{"method":"item/completed","params":{{"item":{{"type":"agentMessage","text":"{text}"}}}}}}"#
                        );
                        if mode == "silent" {
                            return;
                        }
                        if mode == "exit" {
                            std::process::exit(2);
                        }
                        complete(turn, "completed", "null");
                    }
                }
            }
            _ => panic!(),
        }
    }
}
