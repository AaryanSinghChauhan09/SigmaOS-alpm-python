// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-alpm-python — SigmaOS alpm-python component SigmaOS-native component
//!
//! SigmaOS PKGBUILD model: validated metadata, source+checksum pairs, deterministic render.
//! Principles: single responsibility, fail-fast, defensive programming,
//! component isolation, stable API, deterministic tests.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

/// Errors for `PkgbuildError` operations. Fail-fast: invalid input is rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PkgbuildError {
    /// Required PKGBUILD field must not be empty
    EmptyField(String),
    /// Package name violates pacman naming rules
    BadName(String),
    /// pkgrel must be a positive integer
    BadPkgrel(String),
    /// Unsupported target architecture
    BadArch(String),
    /// Source URL already listed
    DuplicateSource(String),
    /// sha256 array length differs from source count
    ChecksumMismatch,
}

impl fmt::Display for PkgbuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyField(x) => write!(f, "required pkgbuild field must not be empty: {x}"),
            Self::BadName(x) => write!(f, "package name violates pacman naming rules: {x}"),
            Self::BadPkgrel(x) => write!(f, "pkgrel must be a positive integer: {x}"),
            Self::BadArch(x) => write!(f, "unsupported target architecture: {x}"),
            Self::DuplicateSource(x) => write!(f, "source url already listed: {x}"),
            Self::ChecksumMismatch => write!(f, "sha256 array length differs from source count"),
        }
    }
}

impl std::error::Error for PkgbuildError {}

/// Arch-supported target architectures (subset of `pacman`'s arch array).
pub const ARCHES: &[&str] = &["x86_64", "any", "aarch64", "armv7h", "i686"];

/// A PKGBUILD package definition (SigmaOS packaging metadata).
#[derive(Debug, Default)]
pub struct Pkgbuild {
    name: String,
    pkgver: String,
    pkgrel: u32,
    arch: Vec<String>,
    depends: Vec<String>,
    makedepends: Vec<String>,
    sources: Vec<(String, String)>,
    env: BTreeMap<String, String>,
}

impl Pkgbuild {
    /// Empty package definition.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set package name; validated against pacman rules `[a-z0-9@._+-]`.
    pub fn name(mut self, v: impl Into<String>) -> Result<Self, PkgbuildError> {
        let v = v.into();
        let ok = !v.is_empty()
            && v.chars().all(|c| {
                c.is_ascii_lowercase()
                    || c.is_ascii_digit()
                    || matches!(c, '@' | '.' | '_' | '+' | '-')
            });
        if !ok {
            return Err(PkgbuildError::BadName(v));
        }
        self.name = v;
        Ok(self)
    }

    /// Set upstream version; must not be empty or contain '-'.
    pub fn pkgver(mut self, v: impl Into<String>) -> Result<Self, PkgbuildError> {
        let v = v.into();
        if v.is_empty() || v.contains('-') {
            return Err(PkgbuildError::EmptyField("pkgver".into()));
        }
        self.pkgver = v;
        Ok(self)
    }

    /// Set package release; must be >= 1.
    pub fn pkgrel(mut self, v: u32) -> Result<Self, PkgbuildError> {
        if v == 0 {
            return Err(PkgbuildError::BadPkgrel(v.to_string()));
        }
        self.pkgrel = v;
        Ok(self)
    }

    /// Add a target architecture; must be in [`ARCHES`].
    pub fn arch(mut self, v: impl Into<String>) -> Result<Self, PkgbuildError> {
        let v = v.into();
        if !ARCHES.contains(&v.as_str()) {
            return Err(PkgbuildError::BadArch(v));
        }
        if !self.arch.contains(&v) {
            self.arch.push(v);
        }
        Ok(self)
    }

    /// Add a runtime dependency.
    pub fn depends(mut self, v: impl Into<String>) -> Self {
        self.depends.push(v.into());
        self
    }

    /// Add a build-time dependency.
    pub fn makedepends(mut self, v: impl Into<String>) -> Self {
        self.makedepends.push(v.into());
        self
    }

    /// Add a `source = url` + `sha256sums` pair; rejects duplicate URLs.
    pub fn source(
        mut self,
        url: impl Into<String>,
        sha256: impl Into<String>,
    ) -> Result<Self, PkgbuildError> {
        let url = url.into();
        if self.sources.iter().any(|(u, _)| u == &url) {
            return Err(PkgbuildError::DuplicateSource(url));
        }
        self.sources.push((url, sha256.into()));
        Ok(self)
    }

    /// Set a PKGBUILD `prepare()`/environment variable.
    pub fn env(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.env.insert(k.into(), v.into());
        self
    }

    /// Validate all required fields are present.
    pub fn validate(&self) -> Result<(), PkgbuildError> {
        for (field, val) in [("name", &self.name), ("pkgver", &self.pkgver)] {
            if val.is_empty() {
                return Err(PkgbuildError::EmptyField(field.into()));
            }
        }
        if self.pkgrel == 0 {
            return Err(PkgbuildError::BadPkgrel(self.pkgrel.to_string()));
        }
        if self.arch.is_empty() {
            return Err(PkgbuildError::EmptyField("arch".into()));
        }
        for a in &self.arch {
            if !ARCHES.contains(&a.as_str()) {
                return Err(PkgbuildError::BadArch(a.clone()));
            }
        }
        Ok(())
    }

    /// Render deterministic PKGBUILD text (sorted env, fixed field order).
    pub fn render(&self) -> Result<String, PkgbuildError> {
        self.validate()?;
        let mut out = String::new();
        out.push_str("# Maintainer: SigmaOS <sigmaos@localhost>\n");
        out.push_str(&format!("pkgname={}\n", self.name));
        out.push_str(&format!("pkgver={}\n", self.pkgver));
        out.push_str(&format!("pkgrel={}\n", self.pkgrel));
        let arch = self.arch.join(" ");
        out.push_str(&format!("arch=({})\n", arch));
        if !self.depends.is_empty() {
            out.push_str(&format!(
                "depends=({})\n",
                self.depends
                    .iter()
                    .map(|d| format!("\"{}\"", d))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        if !self.makedepends.is_empty() {
            out.push_str(&format!(
                "makedepends=({})\n",
                self.makedepends
                    .iter()
                    .map(|d| format!("\"{}\"", d))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        let urls = self
            .sources
            .iter()
            .map(|(u, _)| format!("\"{}\"", u))
            .collect::<Vec<_>>()
            .join(" ");
        let sums = self
            .sources
            .iter()
            .map(|(_, s)| format!("\"{}\"", s))
            .collect::<Vec<_>>()
            .join(" ");
        if !self.sources.is_empty() {
            out.push_str(&format!("source=({})\n", urls));
            out.push_str(&format!("sha256sums=({})\n", sums));
        }
        for (k, v) in &self.env {
            out.push_str(&format!("export {k}=\"{v}\"\n"));
        }
        Ok(out)
    }
}

/// Parse PKGBUILD text into `field -> values`.
///
/// Handles `key=value`, `key=("a" "b")` arrays, `export K="V"` lines,
/// `#` comments (quote-aware), and `\` line continuations. Function
/// bodies and other non-assignment lines are skipped.
pub fn parse_fields(text: &str) -> BTreeMap<String, Vec<String>> {
    // Join continuation lines first.
    let mut logical = String::new();
    for raw in text.lines() {
        let line = raw.trim_end();
        if let Some(stripped) = line.strip_suffix('\\') {
            logical.push_str(stripped);
            logical.push(' ');
        } else {
            logical.push_str(line);
            logical.push('\n');
        }
    }

    let mut fields: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut depth = 0i32;
    let mut pending: Option<(String, String)> = None;
    for raw_line in logical.lines() {
        let line = strip_comment(raw_line).trim().to_string();
        let opens = line.matches('{').count() as i32;
        let closes = line.matches('}').count() as i32;

        // Inside a function body: track braces only.
        if depth > 0 {
            depth += opens - closes;
            continue;
        }
        // Function header line.
        if opens > closes && (line.contains("()") || line.ends_with('{')) {
            depth += opens - closes;
            continue;
        }
        depth += opens - closes;

        // Continuing a multi-line array value.
        if let Some((key, mut value)) = pending.take() {
            value.push(' ');
            value.push_str(&line);
            if value.trim_end().ends_with(')') {
                fields
                    .entry(key)
                    .or_default()
                    .extend(parse_value(value.trim()));
            } else {
                pending = Some((key, value));
            }
            continue;
        }

        if line.is_empty() || line == "}" {
            continue;
        }
        // export K="V"
        if let Some(rest) = line.strip_prefix("export ") {
            if let Some((k, v)) = rest.split_once('=') {
                fields
                    .entry(format!("export:{}", k.trim()))
                    .or_default()
                    .push(unquote(v.trim()).to_string());
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_string();
        if key.is_empty() {
            continue;
        }
        let value = v.trim().to_string();
        if value.starts_with('(') && !value.ends_with(')') {
            pending = Some((key, value));
            continue;
        }
        fields.entry(key).or_default().extend(parse_value(&value));
    }
    fields
}

/// Remove a `#` comment that is not inside quotes.
fn strip_comment(line: &str) -> &str {
    let mut in_s = false;
    let mut in_d = false;
    for (i, c) in line.char_indices() {
        match c {
            '\'' if !in_d => in_s = !in_s,
            '"' if !in_s => in_d = !in_d,
            '#' if !in_s && !in_d => return &line[..i],
            _ => {}
        }
    }
    line
}

/// Parse a PKGBUILD value: `(a "b c")` array or scalar.
fn parse_value(v: &str) -> Vec<String> {
    let v = v.trim();
    if v.starts_with('(') && v.ends_with(')') {
        let inner = &v[1..v.len() - 1];
        split_words(inner)
    } else {
        vec![unquote(v).to_string()]
    }
}

/// Split on whitespace outside quotes, stripping the quotes.
fn split_words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '\'' | '"') => quote = Some(c),
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Strip one layer of surrounding quotes.
fn unquote(v: &str) -> &str {
    let b = v.as_bytes();
    if v.len() >= 2
        && ((b[0] == b'"' && b[v.len() - 1] == b'"') || (b[0] == b'\'' && b[v.len() - 1] == b'\''))
    {
        &v[1..v.len() - 1]
    } else {
        v
    }
}

impl Pkgbuild {
    /// Parse PKGBUILD text into a validated `Pkgbuild`.
    ///
    /// Supports the modeled fields (pkgname/pkgver/pkgrel/arch/depends/
    /// makedepends/source/sha256sums/export). Unknown fields are ignored
    /// by the model but remain visible via [`parse_fields`].
    pub fn parse(text: &str) -> Result<Self, PkgbuildError> {
        let f = parse_fields(text);
        let mut p = Pkgbuild::new();

        if let Some(v) = f.get("pkgname").and_then(|v| v.first()) {
            p = p.name(v.clone())?;
        }
        if let Some(v) = f.get("pkgver").and_then(|v| v.first()) {
            p = p.pkgver(v.clone())?;
        }
        if let Some(v) = f.get("pkgrel").and_then(|v| v.first()) {
            let rel: u32 = v.parse().map_err(|_| PkgbuildError::BadPkgrel(v.clone()))?;
            p = p.pkgrel(rel)?;
        }
        if let Some(archs) = f.get("arch") {
            for a in archs {
                p = p.arch(a.clone())?;
            }
        }
        if let Some(deps) = f.get("depends") {
            for d in deps {
                p = p.depends(d.clone());
            }
        }
        if let Some(mdeps) = f.get("makedepends") {
            for d in mdeps {
                p = p.makedepends(d.clone());
            }
        }
        // Pair source urls with sha256sums positionally.
        let urls = f.get("source").cloned().unwrap_or_default();
        let sums = f.get("sha256sums").cloned().unwrap_or_default();
        for (i, url) in urls.iter().enumerate() {
            let sum = sums.get(i).cloned().unwrap_or_default();
            p = p.source(url.clone(), sum)?;
        }
        // export K="V" lines → env.
        for (k, vals) in &f {
            if let Some(key) = k.strip_prefix("export:") {
                if let Some(v) = vals.first() {
                    p = p.env(key.to_string(), v.clone());
                }
            }
        }
        p.validate()?;
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build() -> Result<Pkgbuild, PkgbuildError> {
        Ok(Pkgbuild::new()
            .name("hello-world")?
            .pkgver("1.0.0")?
            .pkgrel(1)?
            .arch("x86_64")?
            .arch("any")?
            .depends("bash")
            .source("https://example.com/a.tar.gz", "deadbeef")?
            .env("CFLAGS", "-O2"))
    }

    #[test]
    fn renders_valid_pkgbuild() {
        let text = build().unwrap().render().unwrap();
        assert!(text.contains("pkgname=hello-world"));
        assert!(text.contains("pkgver=1.0.0"));
        assert!(text.contains("arch=(x86_64 any)"));
        assert!(text.contains("sha256sums=(\"deadbeef\")"));
        assert!(text.contains("export CFLAGS=\"-O2\""));
    }

    #[test]
    fn bad_name_fails() {
        assert!(matches!(
            Pkgbuild::new().name("Bad Name!"),
            Err(PkgbuildError::BadName(_))
        ));
        assert!(Pkgbuild::new().name("ok-name_1").is_ok());
    }

    #[test]
    fn pkgrel_zero_fails() {
        assert!(matches!(
            Pkgbuild::new().pkgrel(0),
            Err(PkgbuildError::BadPkgrel(_))
        ));
    }

    #[test]
    fn unknown_arch_fails() {
        assert!(matches!(
            Pkgbuild::new().arch("mips"),
            Err(PkgbuildError::BadArch(_))
        ));
    }

    #[test]
    fn duplicate_source_fails() {
        let p = build().unwrap();
        assert!(matches!(
            p.source("https://example.com/a.tar.gz", "x"),
            Err(PkgbuildError::DuplicateSource(_))
        ));
    }

    #[test]
    fn render_requires_required_fields() {
        assert!(matches!(
            Pkgbuild::new().render(),
            Err(PkgbuildError::EmptyField(_))
        ));
    }
}

/// Backwards-compatible component handle (kept for existing callers/tests).
#[derive(Debug, Default)]
pub struct Component {
    name: &'static str,
}

impl Component {
    /// Create the component handle.
    pub fn new() -> Self {
        Self {
            name: "SigmaOS Component",
        }
    }

    /// Component label.
    pub fn name(&self) -> &'static str {
        self.name
    }
}

#[cfg(test)]
mod parse_tests {
    use super::*;

    const SAMPLE: &str = r#"
# comment line
pkgname=hello-world
pkgver=1.2.3
pkgrel=2
arch=(x86_64 any) # trailing comment
depends=("bash" "glibc>=2.0")
makedepends=(cmake)
source=("https://example.com/a.tar.gz" "https://example.com/b.tar.gz")
sha256sums=("aaa" "bbb")
export CFLAGS="-O2"
license=(MIT)
url="https://example.com"
"#;

    #[test]
    fn parse_roundtrip() {
        let p = Pkgbuild::parse(SAMPLE).unwrap();
        let text = p.render().unwrap();
        assert!(text.contains("pkgname=hello-world"));
        assert!(text.contains("arch=(x86_64 any)"));
        assert!(text.contains("depends=(\"bash\" \"glibc>=2.0\")"));
        assert!(text.contains("sha256sums=(\"aaa\" \"bbb\")"));
        // env lands in render as export lines
        assert!(text.contains("export CFLAGS=\"-O2\""));
    }

    #[test]
    fn parse_rejects_missing_name() {
        assert!(Pkgbuild::parse("pkgver=1.0\npkgrel=1\narch=(any)\n").is_err());
    }

    #[test]
    fn parse_fields_ignores_functions() {
        let f = parse_fields("build() {\n  make\n}\npkgname=x\n");
        assert_eq!(f.get("pkgname").unwrap(), &vec!["x".to_string()]);
        assert!(!f.contains_key("build"));
    }
}
