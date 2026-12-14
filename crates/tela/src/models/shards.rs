// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! A Hugging Face index is a single encoder. Never pass an isolated part to Tela.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

const INDEX_SUFFIX: &str = ".index.json";
const GROUP: &str = "text_encoders";
const MAX_HEADER: u64 = 16 * 1024 * 1024;

fn part_prefix(file: &str) -> Option<&str> {
    let (first, total) = file.strip_suffix(".safetensors")?.rsplit_once("-of-")?;
    let (base, ordinal) = first.rsplit_once('-')?;
    let numeric = |v: &str| v.len() == 5 && v.bytes().all(|b| b.is_ascii_digit());
    (numeric(ordinal) && numeric(total)).then_some(base)
}

pub(crate) fn valid_encoder_name(file: &str) -> bool {
    valid_model_name(file.strip_suffix(INDEX_SUFFIX).unwrap_or(file)) && part_prefix(file).is_none()
}

pub(super) fn choices(root: &Path, files: Vec<String>) -> Result<Vec<String>> {
    let directory = model_folder(root, GROUP)?;
    let mut choices = BTreeSet::new();
    for name in files {
        if let Some(prefix) = part_prefix(&name) {
            let index = format!("{prefix}.safetensors{INDEX_SUFFIX}");
            if directory.join(&index).is_file() && checked_model_file(root, GROUP, &index).is_ok() {
                choices.insert(index);
            }
        } else {
            choices.insert(name);
        }
    }
    Ok(choices.into_iter().collect())
}

/// Return the engine argument and the part containing the donor's text width.
pub(crate) fn resolve_encoder(root: &Path, file: &str) -> Result<(PathBuf, PathBuf)> {
    ensure!(
        valid_encoder_name(file),
        "Select a text encoder or its complete safetensors index"
    );
    let path = checked_model_file(root, GROUP, file)?;
    if !file.ends_with(INDEX_SUFFIX) {
        return Ok((path.clone(), path));
    }
    #[derive(serde::Deserialize)]
    struct Index {
        weight_map: BTreeMap<String, String>,
    }
    let input = File::open(&path)?;
    ensure!(
        input.metadata()?.len() <= MAX_HEADER,
        "Text encoder index is too large"
    );
    let index: Index = serde_json::from_reader(input.take(MAX_HEADER))?;
    let parent = Path::new(file).parent().context("Missing encoder folder")?;
    let parts: BTreeSet<_> = index.weight_map.values().collect();
    ensure!(parts.len() <= 1024, "Too many text encoder parts");
    for name in parts {
        ensure!(
            valid_model_name(name),
            "Unexpected path inside text encoder index"
        );
        regular_model(root, GROUP, &parent.join(name).to_string_lossy())?;
    }
    let (_, part) = index
        .weight_map
        .iter()
        .find(|(tensor, _)| tensor.ends_with("embed_tokens.weight"))
        .context("The encoder index has no Qwen text embedding tensor")?;
    let header = regular_model(root, GROUP, &parent.join(part).to_string_lossy())?;
    Ok((path, header))
}
