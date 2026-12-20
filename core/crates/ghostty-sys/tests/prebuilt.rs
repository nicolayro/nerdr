#[path = "../build/prebuilt.rs"]
mod prebuilt;

const COMMIT: &str = "58deb5fb92503433c9da25047f9e7932b0ef1a2c";
const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn sums(header: &str) -> String {
    format!("# ghostty {header}\n{HASH}  libghostty-vt-aarch64-apple-darwin.a.gz\n")
}

#[test]
fn the_hash_for_the_target_is_found() {
    let sums = sums(COMMIT);
    assert_eq!(
        prebuilt::hash(&sums, COMMIT, "aarch64-apple-darwin"),
        Some(HASH)
    );
}

#[test]
fn a_target_without_a_line_has_no_hash() {
    let sums = sums(COMMIT);
    assert_eq!(
        prebuilt::hash(&sums, COMMIT, "x86_64-unknown-linux-gnu"),
        None
    );
}

#[test]
fn hashes_for_another_commit_are_not_used() {
    let sums = sums("573c4a21e02311ae87844af26b6a7a179f82858e");
    assert_eq!(prebuilt::hash(&sums, COMMIT, "aarch64-apple-darwin"), None);
}

#[test]
fn a_line_that_is_not_a_hash_is_ignored() {
    let sums = format!("# ghostty {COMMIT}\nnot-a-hash  libghostty-vt-aarch64-apple-darwin.a.gz\n");
    assert_eq!(prebuilt::hash(&sums, COMMIT, "aarch64-apple-darwin"), None);
}

#[test]
fn the_url_names_the_commit_and_the_target() {
    assert_eq!(
        prebuilt::url(prebuilt::RELEASES, COMMIT, "x86_64-unknown-linux-gnu"),
        "https://github.com/nicolayro/nerdr/releases/download/ghostty-58deb5f/libghostty-vt-x86_64-unknown-linux-gnu.a.gz"
    );
}
