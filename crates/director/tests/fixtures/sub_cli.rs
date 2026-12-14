// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
// Local test double only. No account or network access.
use std::{
    env,
    io::{self, Read},
};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args == ["login", "status"] {
        eprintln!("Logged in using ChatGPT");
        return;
    }
    assert_eq!(args[0], "exec");
    assert!(args.iter().any(|v| v == "--ephemeral"));
    assert!(args.iter().any(|v| v == "gpt-6.3-astra"));
    assert!(
        args.iter()
            .any(|v| v == "model_reasoning_effort=\"medium\"")
    );
    assert!(env::var_os("OPENAI_API_KEY").is_none());
    let mut payload = String::new();
    io::stdin().read_to_string(&mut payload).unwrap();
    if payload.contains("failed") {
        std::process::exit(2)
    }
    let event = if payload.contains("tool") {
        r#"{"type":"item.started","item":{"type":"command_execution"}}"#
    } else {
        assert!(payload.contains("ภาษาไทย"));
        r#"{"type":"item.completed","item":{"type":"agent_message","phase":"final_answer","text":"ทดสอบ"}}"#
    };
    let end = r#"{"type":"turn.completed"}"#;
    println!("{event}\n{end}");
}
