//! PKGBUILD toolkit CLI — parse, validate, lint, and render PKGBUILDs.
//!
//! Usage:
//!   sigmaos-alpm-python check <file>      Validate + lint a PKGBUILD
//!   sigmaos-alpm-python render <file>     Parse and re-render normalized PKGBUILD
//!   sigmaos-alpm-python fields <file>     Dump parsed fields
//!   sigmaos-alpm-python new <name> <ver>  Scaffold a minimal PKGBUILD to stdout

use std::process::ExitCode;

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-alpm-python: {msg}");
    ExitCode::FAILURE
}

macro_rules! pout {
    ($($arg:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout().lock(), $($arg)*);
    }};
}
macro_rules! pout_raw {
    ($($arg:tt)*) => {{
        use std::io::Write;
        let _ = write!(std::io::stdout().lock(), $($arg)*);
    }};
}

fn usage() -> ! {
    eprintln!("usage: sigmaos-alpm-python check|render|fields|new ...");
    std::process::exit(2);
}

/// Lint checks beyond structural validation. Returns (errors, warnings).
fn lint(text: &str) -> (Vec<String>, Vec<String>) {
    let f = sigmaos_alpm_python::parse_fields(text);
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    for req in ["pkgname", "pkgver", "pkgrel", "arch", "source"] {
        if !f.contains_key(req) {
            errors.push(format!("missing required field: {req}"));
        }
    }
    for nice in ["pkgdesc", "url", "license"] {
        if !f.contains_key(nice) {
            warnings.push(format!("missing recommended field: {nice}"));
        }
    }
    if let Some(sums) = f.get("sha256sums") {
        let n_src = f.get("source").map(|v| v.len()).unwrap_or(0);
        if sums.len() != n_src {
            errors.push(format!(
                "sha256sums has {} entries but source has {n_src}",
                sums.len()
            ));
        }
        for s in sums {
            if s == "SKIP" {
                warnings.push("SKIP checksum present — verify it is intentional".into());
            }
        }
    } else {
        warnings.push("no sha256sums field".into());
    }
    if let Some(urls) = f.get("source") {
        for u in urls {
            if u.starts_with("http://") {
                warnings.push(format!("insecure http:// source: {u}"));
            }
            if u.contains("github.com") && u.contains("/archive/refs/heads/") {
                warnings.push(format!("github archive URL may be unstable: {u}"));
            }
        }
    }
    if let Some(ver) = f.get("pkgver").and_then(|v| v.first()) {
        if ver.contains('$') {
            warnings.push(format!("pkgver contains variable expansion: {ver}"));
        }
    }
    if let Some(rel) = f.get("pkgrel").and_then(|v| v.first()) {
        if rel.parse::<u32>().is_err() {
            errors.push(format!("pkgrel is not an integer: {rel}"));
        }
    }
    (errors, warnings)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else { usage() };
    let rest = &args[1..];

    match cmd.as_str() {
        "check" => {
            let Some(file) = rest.first() else { usage() };
            let text = match std::fs::read_to_string(file) {
                Ok(t) => t,
                Err(e) => return fail(format!("{file}: {e}")),
            };
            let (mut errors, warnings) = lint(&text);
            match sigmaos_alpm_python::Pkgbuild::parse(&text) {
                Ok(_) => {}
                Err(e) => errors.push(format!("parse: {e}")),
            }
            for w in &warnings {
                pout!("warning: {w}");
            }
            if errors.is_empty() {
                pout!("{file}: OK");
                ExitCode::SUCCESS
            } else {
                for e in &errors {
                    eprintln!("error: {e}");
                }
                ExitCode::FAILURE
            }
        }
        "render" => {
            let Some(file) = rest.first() else { usage() };
            let text = match std::fs::read_to_string(file) {
                Ok(t) => t,
                Err(e) => return fail(format!("{file}: {e}")),
            };
            match sigmaos_alpm_python::Pkgbuild::parse(&text).and_then(|p| p.render()) {
                Ok(out) => {
                    pout_raw!("{out}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "fields" => {
            let Some(file) = rest.first() else { usage() };
            let text = match std::fs::read_to_string(file) {
                Ok(t) => t,
                Err(e) => return fail(format!("{file}: {e}")),
            };
            for (k, v) in sigmaos_alpm_python::parse_fields(&text) {
                pout!("{k} = {}", v.join(" "));
            }
            ExitCode::SUCCESS
        }
        "new" => {
            let (Some(name), Some(ver)) = (rest.first(), rest.get(1)) else {
                usage()
            };
            // Optional metadata flags: --desc "..." --url "..." --license "..."
            let mut desc = String::new();
            let mut pkgurl = String::new();
            let mut lic = String::from("MIT");
            let mut i = 2;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--desc" => {
                        desc = rest.get(i + 1).cloned().unwrap_or_default();
                        i += 2;
                    }
                    "--url" => {
                        pkgurl = rest.get(i + 1).cloned().unwrap_or_default();
                        i += 2;
                    }
                    "--license" => {
                        lic = rest.get(i + 1).cloned().unwrap_or_else(|| "MIT".into());
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            if desc.is_empty() {
                desc = name
                    .split(['-', '_'])
                    .map(|w| {
                        let mut c = w.chars();
                        match c.next() {
                            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                            None => String::new(),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
            }
            let p = sigmaos_alpm_python::Pkgbuild::new()
                .name(name.clone())
                .and_then(|p| p.pkgver(ver.clone()))
                .and_then(|p| p.pkgrel(1))
                .and_then(|p| p.arch("x86_64"))
                .and_then(|p| p.arch("any"));
            match p.and_then(|p| p.render()) {
                Ok(out) => {
                    // Prepend a build() stub the model cannot express.
                    pout_raw!("{out}");
                    pout!("pkgdesc=\"{desc}\"");
                    pout!("url=\"{pkgurl}\"");
                    pout!("license=({lic})");
                    pout!("\nbuild() {{");
                    pout!("\tcd \"$srcdir\"");
                    pout!("\t./configure --prefix=/usr");
                    pout!("\tmake");
                    pout!("}}");
                    pout!("\npackage() {{");
                    pout!("\tcd \"$srcdir\"");
                    pout!("\tmake DESTDIR=\"$pkgdir\" install");
                    pout!("}}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        _ => usage(),
    }
}
