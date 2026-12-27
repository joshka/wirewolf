//! Keeps `docs/cli.md` in step with `--help`, and `docs/config.md` with the default config.
//!
//! When a flag, help text, or default changes, these tests fail; regenerate the pages with `WIREWOLF_BLESS=1 cargo test -p wirewolf-cli --test
//! cli_reference`.

use std::path::Path;

use clap::CommandFactory;
use wirewolf_cli::Cli;
use wirewolf_core::config::DEFAULT_TOML;

const HEADER: &str = "\
# Command line

<!-- Generated from `--help` by crates/wirewolf-cli/tests/cli_reference.rs. Don't edit by hand:
     run `WIREWOLF_BLESS=1 cargo test -p wirewolf-cli --test cli_reference`. -->

Every flag that names an environment variable can be set with it instead. Flags and env vars
override `wirewolf.toml`; see [Configuration](configuration.md) for how the config is loaded, and
[In the terminal](terminal.md) for what the commands are for.
";

const CONFIG_HEADER: &str = "\
# Config file

<!-- Generated from crates/wirewolf-core/src/default.toml by
     crates/wirewolf-cli/tests/cli_reference.rs. Don't edit by hand: run
     `WIREWOLF_BLESS=1 cargo test -p wirewolf-cli --test cli_reference`. -->

Every setting in `wirewolf.toml`, with its default. Your file needs only the ones you change. See
[Configuration](configuration.md) for where the file goes, and what overrides it.
";

#[test]
fn cli_reference_matches_help() {
    check("cli.md", &render());
}

#[test]
fn config_reference_matches_the_defaults() {
    check("config.md", &render_config());
}

/// Compares a generated page with the one in `docs/`, or writes it when `WIREWOLF_BLESS` is set.
fn check(page: &str, expected: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(page);
    if std::env::var_os("WIREWOLF_BLESS").is_some() {
        std::fs::write(&path, expected).unwrap();
        return;
    }
    let Ok(actual) = std::fs::read_to_string(&path) else {
        // Outside the workspace (a packaged crate) there's no docs directory to check.
        return;
    };
    assert!(
        actual == expected,
        "docs/{page} is out of date. Regenerate it with \
         `WIREWOLF_BLESS=1 cargo test -p wirewolf-cli --test cli_reference`."
    );
}

/// One section per table of the default config, so the page has a heading to link to for each.
fn render_config() -> String {
    let mut out = String::from(CONFIG_HEADER);
    let mut body = String::new();
    let mut title = "General".to_string();
    let mut flush = |title: &str, body: &str| {
        if !body.trim().is_empty() {
            out.push_str(&format!("\n## {title}\n\n```toml\n{}\n```\n", body.trim()));
        }
    };
    for line in DEFAULT_TOML.lines() {
        // Subtables such as [thresholds.dns] and [[dns.resolvers]] stay with their parent.
        let table = line.strip_prefix('[').and_then(|l| l.split(']').next()).filter(|t| !t.starts_with('[') && !t.contains('.'));
        if let Some(table) = table {
            flush(&title, &body);
            title = format!("`[{table}]`");
            body.clear();
        }
        body.push_str(line);
        body.push('\n');
    }
    flush(&title, &body);
    out
}

fn render() -> String {
    let mut out = String::from(HEADER);
    let mut root = Cli::command().term_width(100);
    root.build();
    section(&mut out, &mut root, "wirewolf");
    out
}

fn section(out: &mut String, cmd: &mut clap::Command, path: &str) {
    let help = cmd.render_long_help().to_string();
    out.push_str(&format!("\n## `{path}`\n\n```text\n{}\n```\n", clean(&help)));
    for sub in cmd.get_subcommands_mut().filter(|s| s.get_name() != "help") {
        let name = format!("{path} {}", sub.get_name());
        section(out, sub, &name);
    }
}

/// Drops values clap shows for env vars that happen to be set, and trailing spaces.
fn clean(help: &str) -> String {
    let lines = help.trim_end().lines().map(|line| {
        let mut line = line.trim_end().to_string();
        if let Some(start) = line.find("[env: ")
            && let Some(eq) = line[start..].find('=')
            && let Some(end) = line[start..].find(']')
        {
            line.replace_range(start + eq..start + end, "");
        }
        line
    });
    lines.collect::<Vec<_>>().join("\n")
}
