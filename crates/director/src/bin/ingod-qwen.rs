// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use anyhow::{Result, ensure};
use std::io::{self, Read};

fn main() -> Result<()> {
    let model = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "qwen4-35b-a3b@basalt".into());
    let mut instruction = String::new();
    io::stdin()
        .take(256 * 1024 + 1)
        .read_to_string(&mut instruction)?;
    ensure!(
        !instruction.trim().is_empty(),
        "Provide an instruction on stdin"
    );
    println!(
        "{}",
        ingod_director::invoke_local_qwen(&model, &instruction)?
    );
    Ok(())
}
