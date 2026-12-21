/// Upstream's releases, also for forks, which then need no releases of their own.
pub const RELEASES: &str = "https://github.com/nicolayro/nerdr/releases/download";

pub fn tag(commit: &str) -> String {
    format!("ghostty-{}", &commit[..7])
}

pub fn asset(rust_target: &str) -> String {
    format!("libghostty-vt-{rust_target}.a.gz")
}

pub fn url(releases: &str, commit: &str, rust_target: &str) -> String {
    format!(
        "{}/{}/{}",
        releases.trim_end_matches('/'),
        tag(commit),
        asset(rust_target)
    )
}

/// The hash of the target's library in `ghostty.sha256`, in `shasum -a 256` format under a
/// `# ghostty <commit>` line. Hashes for another commit are not used: they would be for
/// libraries built from other sources.
pub fn hash<'a>(sums: &'a str, commit: &str, rust_target: &str) -> Option<&'a str> {
    let mut lines = sums.lines();
    let header = lines.next()?.strip_prefix("# ghostty ")?;
    if header.trim() != commit {
        return None;
    }
    let asset = asset(rust_target);
    lines
        .filter_map(|line| line.split_once("  "))
        .find(|(_, name)| name.trim() == asset)
        .map(|(hash, _)| hash.trim())
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}
