//! `ac-parity`: compares the Rust magic preview recordings with the Java ones.
//!
//! ```text
//! ac-parity record  --out DIR [--inputs FILE] [--magics FILE] [--seed N]
//! ac-parity compare --java DIR --rust DIR [--tolerance T] [--verbose]
//! ```
//!
//! `record` runs every Rust preview scenario headless (fixed `deltaTime`, seeded RNG) and writes
//! one `<magic>.json` per magic. `compare` reads two directories of such files and prints one line
//! per magic: `MATCH`, or `MISMATCH` with the first diverging frame.
//!
//! The Java side is the production `PreviewRecorder` over the same inputs. Java's only preview
//! export task (`./gradlew test -PpreviewExport=true`, `MagicScenarioPreviewTest`) writes the
//! legacy offline fixtures, not the production recorder, so export from a throwaway copy of the
//! Java checkout: add `fixtures/ParityExportTest.java` under
//! `src/test/java/com/wordonline/server/game/preview/`, then run
//! `./gradlew test --tests '*ParityExportTest' -Dparity.out=DIR` (or pass the directory through a
//! `systemProperty 'parity.out'` line in the test task). It writes `<magic>.json`,
//! `_inputs.json` (the fixture inputs, also in `fixtures/preview-inputs.json`), `_magics.txt` and
//! `_failures.txt`. Java draws from `ThreadLocalRandom`, which cannot be seeded, so magics that
//! draw random numbers cannot match frame for frame.

mod compare;
mod record;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage:
  ac-parity record  --out DIR [--inputs FILE] [--magics FILE] [--seed N]
  ac-parity compare --java DIR --rust DIR [--tolerance T] [--verbose]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error:#}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> anyhow::Result<ExitCode> {
    let Some((command, options)) = args.split_first() else {
        anyhow::bail!("missing command");
    };
    let options = Options::parse(options)?;
    match command.as_str() {
        "record" => {
            let out = options.path("--out")?;
            let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
            let inputs = options
                .optional_path("--inputs")
                .unwrap_or_else(|| fixtures.join("preview-inputs.json"));
            let magics = options
                .optional_path("--magics")
                .unwrap_or_else(|| fixtures.join("preview-magics.txt"));
            let seed = options
                .value("--seed")
                .map(str::parse::<i64>)
                .transpose()?
                .unwrap_or(0);
            let failures = record::record_all(&inputs, &magics, &out, seed)?;
            Ok(if failures == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        "compare" => {
            let java = options.path("--java")?;
            let rust = options.path("--rust")?;
            let tolerance = options
                .value("--tolerance")
                .map(str::parse::<f64>)
                .transpose()?
                .unwrap_or(compare::DEFAULT_TOLERANCE);
            let summary =
                compare::compare_directories(&java, &rust, tolerance, options.flag("--verbose"))?;
            Ok(if summary.mismatched == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        other => anyhow::bail!("unknown command {other}"),
    }
}

struct Options {
    pairs: Vec<(String, Option<String>)>,
}

impl Options {
    fn parse(args: &[String]) -> anyhow::Result<Options> {
        let mut pairs = Vec::new();
        let mut index = 0;
        while index < args.len() {
            let name = &args[index];
            if !name.starts_with("--") {
                anyhow::bail!("unexpected argument {name}");
            }
            let value = args.get(index + 1).filter(|value| !value.starts_with("--"));
            pairs.push((name.clone(), value.cloned()));
            index += if value.is_some() { 2 } else { 1 };
        }
        Ok(Options { pairs })
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(key, _)| key == name)
            .and_then(|(_, value)| value.as_deref())
    }

    fn flag(&self, name: &str) -> bool {
        self.pairs.iter().any(|(key, _)| key == name)
    }

    fn optional_path(&self, name: &str) -> Option<PathBuf> {
        self.value(name).map(PathBuf::from)
    }

    fn path(&self, name: &str) -> anyhow::Result<PathBuf> {
        self.optional_path(name)
            .ok_or_else(|| anyhow::anyhow!("{name} is required"))
    }
}
