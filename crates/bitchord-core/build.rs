use std::fs;
use std::path::Path;

const KEY: &str = "BITCHORD_DEFAULT_RELAY_URL";
const ENV_PATH: &str = "../../.env";

fn clean_value(raw: &str) -> String {
    let trimmed = raw.trim();
    let unquoted = if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };
    unquoted.trim().to_string()
}

fn read_from_dotenv(path: &Path) -> Option<String> {
    let contents = fs::read_to_string(path).ok()?;
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        if k.trim() == KEY {
            let val = clean_value(v);
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-env-changed={KEY}");
    println!("cargo:rerun-if-changed={ENV_PATH}");

    let value = std::env::var(KEY)
        .ok()
        .map(|v| clean_value(&v))
        .filter(|v| !v.is_empty())
        .or_else(|| read_from_dotenv(Path::new(ENV_PATH)));

    if let Some(val) = value {
        println!("cargo:rustc-env={KEY}={val}");
    }
}
