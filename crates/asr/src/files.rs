// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Small readers for the model's own files: a SentencePiece model (protobuf) and a NumPy .npz,
//! so that no tokenizer or NumPy library is needed.

use anyhow::{Context, Result, bail, ensure};
use std::{collections::HashMap, fs, io::Read, path::Path};

/// The pieces of a SentencePiece model, in id order, enough to turn ids back into text.
pub struct Pieces {
    pieces: Vec<(String, i32)>,
}

const UNKNOWN: i32 = 2;
const CONTROL: i32 = 3;
const BYTE: i32 = 6;

impl Pieces {
    pub fn read(path: &Path) -> Result<Self> {
        let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
        let mut pieces = Vec::new();
        let mut reader = Proto(&bytes);
        while let Some((field, value)) = reader.next()? {
            if let (1, Field::Bytes(message)) = (field, value) {
                let (mut text, mut kind) = (String::new(), 1);
                let mut inner = Proto(message);
                while let Some((field, value)) = inner.next()? {
                    match (field, value) {
                        (1, Field::Bytes(raw)) => text = String::from_utf8(raw.to_vec())?,
                        (3, Field::Varint(value)) => kind = value as i32,
                        _ => {}
                    }
                }
                pieces.push((text, kind));
            }
        }
        ensure!(!pieces.is_empty(), "{} holds no pieces", path.display());
        Ok(Self { pieces })
    }

    pub fn len(&self) -> usize {
        self.pieces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// The text of one piece as it shows inside a sentence ("▁" marks a space).
    pub fn piece(&self, id: usize) -> &str {
        self.pieces.get(id).map_or("", |(text, _)| text.as_str())
    }

    /// Ids to text, as SentencePiece's own decode does it.
    pub fn decode(&self, ids: &[usize]) -> String {
        let mut bytes = Vec::new();
        for &id in ids {
            let Some((text, kind)) = self.pieces.get(id) else { continue };
            match *kind {
                UNKNOWN => bytes.extend_from_slice(" \u{2047} ".as_bytes()),
                CONTROL => {}
                BYTE => {
                    if let Some(value) = text.strip_prefix("<0x").and_then(|hex| hex.strip_suffix('>'))
                        && let Ok(byte) = u8::from_str_radix(value, 16)
                    {
                        bytes.push(byte);
                    }
                }
                _ => bytes.extend_from_slice(text.replace('\u{2581}', " ").as_bytes()),
            }
        }
        String::from_utf8_lossy(&bytes).trim_start_matches(' ').to_string()
    }
}

enum Field<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed,
}

struct Proto<'a>(&'a [u8]);

impl<'a> Proto<'a> {
    fn varint(&mut self) -> Result<u64> {
        let mut value = 0_u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = self.0.split_first().context("protobuf ends inside a number")?;
            self.0 = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        bail!("protobuf number is too long")
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        ensure!(self.0.len() >= count, "protobuf ends inside a field");
        let (head, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(head)
    }

    fn next(&mut self) -> Result<Option<(u64, Field<'a>)>> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let key = self.varint()?;
        let field = match key & 7 {
            0 => Field::Varint(self.varint()?),
            1 => {
                self.take(8)?;
                Field::Fixed
            }
            2 => {
                let count = usize::try_from(self.varint()?)?;
                Field::Bytes(self.take(count)?)
            }
            5 => {
                self.take(4)?;
                Field::Fixed
            }
            other => bail!("protobuf wire type {other} is not supported"),
        };
        Ok(Some((key >> 3, field)))
    }
}

/// The float arrays of a NumPy .npz, by name, flattened in C order, with their shapes.
/// An array: its shape and its values.
pub type Array = (Vec<usize>, Vec<f32>);

pub fn read_npz(path: &Path) -> Result<HashMap<String, Array>> {
    let mut archive = zip::ZipArchive::new(fs::File::open(path).with_context(|| format!("open {}", path.display()))?)?;
    let mut arrays = HashMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name()?.trim_end_matches(".npy").to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        arrays.insert(name.clone(), read_npy(&bytes).with_context(|| format!("{} in {}", name, path.display()))?);
    }
    Ok(arrays)
}

fn read_npy(bytes: &[u8]) -> Result<(Vec<usize>, Vec<f32>)> {
    ensure!(bytes.starts_with(b"\x93NUMPY") && bytes.len() > 10, "not a .npy array");
    let (length, start) = match bytes[6] {
        1 => (usize::from(u16::from_le_bytes([bytes[8], bytes[9]])), 10),
        2 | 3 => {
            ensure!(bytes.len() > 12, "not a .npy array");
            (u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize, 12)
        }
        version => bail!(".npy version {version} is not supported"),
    };
    let header = std::str::from_utf8(bytes.get(start..start + length).context(".npy header is cut short")?)?;
    ensure!(!header.contains("'fortran_order': True"), "Fortran-ordered arrays are not supported");
    let shape: Vec<usize> = header
        .split("'shape':")
        .nth(1)
        .and_then(|rest| rest.split_once('(').and_then(|(_, tail)| tail.split_once(')')))
        .map(|(inside, _)| inside.split(',').filter_map(|value| value.trim().parse().ok()).collect())
        .context(".npy header has no shape")?;
    let data = &bytes[start + length..];
    let count: usize = shape.iter().product();
    let values: Vec<f32> = if header.contains("'<f4'") {
        data.as_chunks::<4>().0.iter().map(|chunk| f32::from_le_bytes(*chunk)).collect()
    } else if header.contains("'<f8'") {
        data.as_chunks::<8>().0.iter().map(|chunk| f64::from_le_bytes(*chunk) as f32).collect()
    } else {
        bail!(".npy array is not little-endian float")
    };
    ensure!(values.len() == count, ".npy holds {} values for shape {:?}", values.len(), shape);
    Ok((shape, values))
}
