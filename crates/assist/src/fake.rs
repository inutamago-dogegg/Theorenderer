// Compiled separately by the runner test.
use std::{
    env, fs,
    io::{self, Read},
    process::Command,
    thread,
    time::Duration,
};
fn main() {
    let args: Vec<_> = env::args().collect();
    if args[1] == "grandchild" {
        thread::sleep(Duration::from_millis(850));
        fs::write("../escaped", "alive").unwrap();
        return;
    }
    assert_eq!(args[1], "exec");
    assert!(args.windows(2).any(|w| w == ["--sandbox", "read-only"]));
    assert!(
        args.windows(2)
            .any(|w| w == ["--output-schema", "schema.json"])
    );
    assert!(fs::read_to_string("schema.json").unwrap().contains("edits"));
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    assert_eq!(input, fs::read_to_string("request.txt").unwrap());
    assert_eq!(fs::read("frame-0.png").unwrap(), [1, 2]);
    println!(r#"{{"type":"thread.started","thread_id":"aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"}}"#);
    println!(r#"{{"type":"turn.started"}}"#);
    if args.iter().any(|a| a == "quota") {
        eprintln!("usage limit try again at 19:10");
        std::process::exit(1)
    }
    if args.iter().any(|a| a == "offline") {
        println!(r#"{{"type":"turn.failed","error":{{"message":"network error"}}}}"#);
        return;
    }
    if args.iter().any(|a| a == "broken") {
        println!(r#"{{"type":"item.completed","item":{{"type":"agent_message","text":"oops"}}}}"#);
        println!(r#"{{"type":"turn.completed"}}"#);
        return;
    }
    if args.iter().any(|a| a == "wait") {
        let mut child = Command::new(env::current_exe().unwrap())
            .arg("grandchild")
            .spawn()
            .unwrap();
        println!(r#"{{"type":"item.started"}}"#);
        child.wait().unwrap();
        thread::sleep(Duration::from_secs(12));
        return;
    }
    if args.iter().any(|a| a == "resume") {
        assert!(
            args.windows(2)
                .any(|w| w == ["resume", "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"])
        );
        assert!(args.windows(2).any(|w| w == ["--effort", "high"]));
    }
    println!(
        "{}",
        r#"{"type":"item.completed","item":{"type":"agent_message","text":"{\"edits\":[{\"op\":\"set\",\"target\":\"m1\",\"field\":\"opacity\",\"value\":100,\"seconds\":null}]}"}}"#
    );
    if args.iter().any(|a| a == "cut") {
        std::process::exit(2)
    }
    if !args.iter().any(|a| a == "silent") {
        println!(r#"{{"type":"turn.completed"}}"#);
    }
}
