//! Minimal command-line parsing: positional words and `--name value` options.

use std::collections::HashMap;

pub struct Args {
    positional: Vec<String>,
    options: HashMap<String, String>,
}

impl Args {
    /// `allowed` lists the option names (without dashes) the subcommand understands.
    pub fn parse(words: &[String], allowed: &[&str]) -> Result<Args, String> {
        let mut positional = Vec::new();
        let mut options = HashMap::new();
        let mut words = words.iter();
        while let Some(word) = words.next() {
            let Some(name) = word.strip_prefix("--") else {
                positional.push(word.clone());
                continue;
            };
            if !allowed.contains(&name) {
                return Err(format!("unknown option --{name}"));
            }
            let value = words.next().ok_or_else(|| format!("--{name} needs a value"))?;
            options.insert(name.to_owned(), value.clone());
        }
        Ok(Args { positional, options })
    }

    /// Exactly `N` positional arguments, or the usage error.
    pub fn positional<const N: usize>(&self) -> Result<[&str; N], String> {
        let words: Vec<&str> = self.positional.iter().map(String::as_str).collect();
        <[&str; N]>::try_from(words)
            .map_err(|words| format!("expected {N} arguments, got {}", words.len()))
    }

    pub fn option(&self, name: &str) -> Option<&str> {
        self.options.get(name).map(String::as_str)
    }

    pub fn required(&self, name: &str) -> Result<&str, String> {
        self.option(name).ok_or_else(|| format!("--{name} is required"))
    }
}
