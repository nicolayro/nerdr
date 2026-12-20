//! Links libghostty-vt from a per-machine cache. The library is downloaded from upstream's
//! releases when `ghostty.sha256` has a hash for this commit and target, so a build needs no
//! Zig. Otherwise it is built with Zig once per Ghostty commit, Zig target and Zig version,
//! from the source `scripts/fetch-ghostty.sh` puts in the same cache; keep the paths in
//! sync with it.

#[path = "build/prebuilt.rs"]
mod prebuilt;
#[path = "build/zig.rs"]
mod zig;

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;

fn cache_root() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .expect("neither XDG_CACHE_HOME nor HOME is set");
    base.join("nerdr-core/ghostty")
}

fn zig_version(zig: &str) -> String {
    let out = Command::new(zig)
        .arg("version")
        .output()
        .unwrap_or_else(|e| panic!("cannot run `{zig} version`: {e}. Install Zig with 'brew install zig' or from https://ziglang.org/download/"));
    assert!(
        out.status.success(),
        "`{zig} version` failed ({}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr).trim()
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let commit_file = manifest.join("ghostty.commit");
    let commit = fs::read_to_string(&commit_file).unwrap().trim().to_owned();
    let short = &commit[..7];

    println!("cargo:rerun-if-changed={}", commit_file.display());
    println!("cargo:rerun-if-changed=src/bindings.rs");
    println!("cargo:rerun-if-env-changed=ZIG");
    println!("cargo:rerun-if-env-changed=XDG_CACHE_HOME");

    let bindings = fs::read_to_string(manifest.join("src/bindings.rs")).unwrap();
    let bindings_commit = bindings
        .lines()
        .next()
        .unwrap_or("")
        .trim_start_matches("// ghostty ");
    assert_eq!(
        bindings_commit, commit,
        "bindings are for ghostty {bindings_commit}, not {commit}: run scripts/gen-ghostty-bindings.sh"
    );

    println!("cargo:rerun-if-changed=ghostty.sha256");
    println!("cargo:rerun-if-env-changed=NERDR_GHOSTTY_FROM_SOURCE");
    println!("cargo:rerun-if-env-changed=NERDR_GHOSTTY_RELEASES");

    let rust_target = std::env::var("TARGET").unwrap();
    let cache = cache_root();
    let sums = fs::read_to_string(manifest.join("ghostty.sha256")).unwrap_or_default();
    let from_source =
        std::env::var("NERDR_GHOSTTY_FROM_SOURCE").is_ok_and(|v| !v.is_empty() && v != "0");
    let hash = prebuilt::hash(&sums, &commit, &rust_target).filter(|_| !from_source);
    let lib_dir = match hash.map(|h| download(&cache, &commit, &rust_target, h)) {
        Some(Ok(dir)) => dir,
        Some(Err(e)) => {
            println!("cargo:warning=no prebuilt libghostty-vt ({e}), building it from source");
            from_source_dir(&cache, &commit, short, &rust_target)
        }
        None => from_source_dir(&cache, &commit, short, &rust_target),
    };
    let lib = lib_dir.join("libghostty-vt.a");

    println!("cargo:rerun-if-changed={}", lib.display());
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=static=ghostty-vt");
}

fn from_source_dir(cache: &Path, commit: &str, short: &str, rust_target: &str) -> PathBuf {
    let zig_target = zig::zig_target(rust_target)
        .unwrap_or_else(|| panic!("ghostty-sys: no Zig target for {rust_target}"));
    let src = cache.join("src").join(commit);
    let zig = std::env::var("ZIG").unwrap_or_else(|_| "zig".into());
    let version = zig_version(&zig);
    let key = format!("{commit}-{zig_target}-zig{version}");
    let lib_dir = cache.join("lib").join(&key);
    let lib = lib_dir.join("libghostty-vt.a");
    if !lib.exists() {
        build(
            &zig, &version, short, zig_target, cache, &src, &key, &lib_dir, &lib,
        );
    }
    lib_dir
}

/// With `curl`, `gzip` and `shasum` or `sha256sum`, which macOS and Linux have, so the
/// download adds no crates.
fn download(cache: &Path, commit: &str, rust_target: &str, hash: &str) -> Result<PathBuf, String> {
    let key = format!("{commit}-{rust_target}-prebuilt");
    let lib_dir = cache.join("lib").join(&key);
    let lib = lib_dir.join("libghostty-vt.a");
    if lib.exists() {
        return Ok(lib_dir);
    }
    fs::create_dir_all(cache.join("lib")).map_err(|e| e.to_string())?;
    let lock =
        File::create(cache.join("lib").join(format!("{key}.lock"))).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    if lib.exists() {
        return Ok(lib_dir);
    }

    let releases =
        std::env::var("NERDR_GHOSTTY_RELEASES").unwrap_or_else(|_| prebuilt::RELEASES.into());
    let url = prebuilt::url(&releases, commit, rust_target);
    let tmp = cache.join("lib").join(format!("{key}.tmp"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let gz = tmp.join(prebuilt::asset(rust_target));
    let status = Command::new("curl")
        .args(["-fsSL", "--retry", "3", "-o"])
        .arg(&gz)
        .arg(&url)
        .status()
        .map_err(|e| format!("cannot run curl: {e}"))?;
    if !status.success() {
        return Err(format!("curl {url}: {status}"));
    }
    let got = sha256(&gz)?;
    if got != hash {
        return Err(format!(
            "{url} has sha256 {got}, ghostty.sha256 says {hash}"
        ));
    }
    let unpacked = File::create(tmp.join("libghostty-vt.a")).map_err(|e| e.to_string())?;
    let status = Command::new("gzip")
        .arg("-dc")
        .arg(&gz)
        .stdout(unpacked)
        .status()
        .map_err(|e| format!("cannot run gzip: {e}"))?;
    if !status.success() {
        return Err(format!("gzip -dc {}: {status}", gz.display()));
    }
    fs::create_dir_all(&lib_dir).map_err(|e| e.to_string())?;
    fs::rename(tmp.join("libghostty-vt.a"), &lib).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&tmp);
    Ok(lib_dir)
}

fn sha256(file: &Path) -> Result<String, String> {
    for (program, args) in [("shasum", &["-a", "256"][..]), ("sha256sum", &[][..])] {
        if let Ok(out) = Command::new(program).args(args).arg(file).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(hash) = text.split_whitespace().next() {
                    return Ok(hash.to_owned());
                }
            }
        }
    }
    Err("neither shasum nor sha256sum works".into())
}

#[allow(clippy::too_many_arguments)]
fn build(
    zig: &str,
    version: &str,
    short: &str,
    zig_target: &str,
    cache: &Path,
    src: &Path,
    key: &str,
    lib_dir: &Path,
    lib: &Path,
) {
    let deps = cache.join("deps").join(src.file_name().unwrap()).join("p");
    assert!(
        deps.is_dir(),
        "{} missing: run scripts/fetch-ghostty.sh first",
        deps.display()
    );
    let zon = fs::read_to_string(src.join("build.zig.zon")).unwrap_or_else(|_| {
        panic!(
            "{} missing: run scripts/fetch-ghostty.sh first",
            src.display()
        )
    });
    let minimum = zig::minimum_from_zon(&zon).expect("build.zig.zon has no minimum_zig_version");
    assert!(
        zig::version_at_least(version, minimum),
        "Ghostty {short} needs Zig >= {minimum}, found {version}. Install it with 'brew install zig' or from https://ziglang.org/download/"
    );

    fs::create_dir_all(cache.join("lib")).unwrap();
    let lock = File::create(cache.join("lib").join(format!("{key}.lock"))).unwrap();
    lock.lock().unwrap();
    if lib.exists() {
        return;
    }

    println!("cargo:warning=building libghostty-vt {short} for {zig_target}, once per machine");
    let prefix = cache.join("lib").join(format!("{key}.tmp"));
    let _ = fs::remove_dir_all(&prefix);
    // A fresh global cache per build: Zig 0.17 can crash when the shared one holds an
    // archive of a package that `--system` lacks.
    let global = cache.join("lib").join(format!("{key}.zig-global"));
    let _ = fs::remove_dir_all(&global);
    let status = Command::new(zig)
        .env("ZIG_GLOBAL_CACHE_DIR", &global)
        .current_dir(src)
        .args([
            "build",
            "-Demit-lib-vt",
            "-Demit-xcframework=false",
            "-Doptimize=ReleaseFast",
        ])
        .arg(format!("-Dtarget={zig_target}"))
        .arg("--system")
        .arg(&deps)
        .arg("--prefix")
        .arg(&prefix)
        .arg("--cache-dir")
        .arg(cache.join("zig-cache"))
        .status()
        .unwrap_or_else(|e| panic!("cannot run {zig}: {e}"));
    assert!(
        status.success(),
        "zig build of libghostty-vt failed: {status}"
    );

    fs::create_dir_all(lib_dir).unwrap();
    let built = prefix.join("lib/libghostty-vt.a");
    let staged = lib_dir.join("libghostty-vt.a.part");
    fs::copy(&built, &staged).unwrap_or_else(|e| panic!("{}: {e}", built.display()));
    fs::rename(&staged, lib).unwrap();
    let _ = fs::remove_dir_all(&prefix);
    let _ = fs::remove_dir_all(&global);
}
