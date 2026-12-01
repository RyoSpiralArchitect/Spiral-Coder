//! A bounded diagnostic for one failing unittest whose JSON output came from a local CLI.
use anyhow::{ensure, Context, Result};
use std::process::Command;

#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    python: String,
    flags: String,
    method: String,
    line: usize,
    label: String,
    local: String,
    source_hash: String,
    #[arg(required = true, num_args = 1..=16)]
    fields: Vec<String>,
}

pub(crate) fn identifier(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !name.as_bytes()[0].is_ascii_digit()
}

impl Args {
    pub(crate) fn valid(&self) -> bool {
        matches!(self.python.as_str(), "python" | "python3")
            && self.flags.starts_with('B')
            && self.flags.len() <= 4
            && self.flags.chars().all(|f| "BSu".contains(f))
            && self.method.len() <= 512
            && self.method.split('.').count() >= 3
            && self.method.split('.').all(identifier)
            && self.line > 0
            && Self::valid_label(&self.label)
            && identifier(&self.local)
            && self.source_hash.len() == 64
            && self.source_hash.bytes().all(|b| b.is_ascii_hexdigit())
            && !self.fields.is_empty()
            && self.fields.len() <= 16
            && self.fields.iter().all(|pair| {
                pair.split_once('=')
                    .is_some_and(|(k, v)| identifier(k) && v.parse::<i64>().is_ok())
            })
    }

    pub(crate) fn valid_label(label: &str) -> bool {
        label.len() <= 128
            && label.split_once('=').is_some_and(|(key, value)| {
                !key.is_empty()
                    && !value.is_empty()
                    && [key, value].iter().all(|s| {
                        s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                    })
            })
    }

    pub(crate) fn run(self) -> Result<()> {
        ensure!(self.valid(), "invalid focused fixture probe arguments");
        let status = Command::new(self.python)
            .args(self.flags.chars().map(|c| format!("-{c}")))
            .args([
                "-c",
                include_str!("fixture_input_probe.py"),
                &self.method,
                &self.line.to_string(),
                &self.label,
                &self.local,
                &self.source_hash,
            ])
            .args(self.fields)
            .status()
            .context("launch focused fixture comparison")?;
        ensure!(
            status.success(),
            "focused fixture comparison was inconclusive"
        );
        Ok(())
    }
}
