use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub fn run() -> ExitCode {
    let require_local = env::var("TBS_REQUIRE_LOCAL").ok().as_deref() == Some("1");
    let root = repo_root();
    let dir = root.join("assets").join("data").join("imports");
    let records = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) => {
            eprintln!("cannot read {}: {err}", dir.display());
            return ExitCode::from(1);
        }
    };

    let mut tsv_paths = Vec::new();
    for entry in records {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                eprintln!("cannot read an entry in {}: {err}", dir.display());
                return ExitCode::from(1);
            }
        };
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("tsv") {
            tsv_paths.push(path);
        }
    }
    tsv_paths.sort();

    if tsv_paths.is_empty() {
        println!("no import records in {}", dir.display());
        return ExitCode::SUCCESS;
    }

    let mut present = 0u32;
    let mut missing_committed = 0u32;
    let mut missing_local = 0u32;
    let mut bad_rows = 0u32;

    for path in &tsv_paths {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) => {
                eprintln!("cannot read {}: {err}", path.display());
                return ExitCode::from(1);
            }
        };
        for (line_no, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some(row) = parse_row(line) else {
                if is_header(line) {
                    continue;
                }
                eprintln!(
                    "{}:{}: expected 5 tab-separated fields",
                    path.display(),
                    line_no + 1
                );
                bad_rows += 1;
                continue;
            };
            let dest = resolve_dest(&root, &row.dest);
            if dest.is_none() {
                eprintln!(
                    "{}:{}: dest escapes the repository: {}",
                    path.display(),
                    line_no + 1,
                    row.dest
                );
                bad_rows += 1;
                continue;
            }
            let dest = dest.unwrap();
            if dest.is_file() {
                present += 1;
                continue;
            }
            if row.committed {
                eprintln!("missing committed asset: {}", row.dest);
                missing_committed += 1;
            } else {
                eprintln!("missing local asset: {}", row.dest);
                missing_local += 1;
            }
        }
    }

    println!(
        "import files: {}, present: {present}, missing committed: {missing_committed}, missing local: {missing_local}, bad rows: {bad_rows}",
        tsv_paths.len()
    );
    if bad_rows > 0 || missing_committed > 0 || (require_local && missing_local > 0) {
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

struct Row {
    dest: String,
    committed: bool,
}

fn is_header(line: &str) -> bool {
    line.split('\t').next() == Some("role")
}

fn parse_row(line: &str) -> Option<Row> {
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() != 5 {
        return None;
    }
    let committed = match fields[4] {
        "yes" => true,
        "no" => false,
        _ => return None,
    };
    Some(Row {
        dest: fields[1].to_string(),
        committed,
    })
}

fn resolve_dest(root: &Path, dest: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    for part in dest.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return None;
        }
        path.push(part);
    }
    Some(path)
}

fn repo_root() -> PathBuf {
    let mut dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if dir.join("Cargo.toml").is_file() {
            return dir;
        }
        if !dir.pop() {
            return env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_committed_and_local_rows() {
        let committed =
            parse_row("streets\tassets/kenney/road.glb\tI:\\src\\road.glb\tCC0\tyes").expect("row");
        assert!(committed.committed);
        assert_eq!(committed.dest, "assets/kenney/road.glb");

        let local = parse_row("rain\tassets/third-party/audio/rain.wav\tI:\\rain.wav\tbundle\tno")
            .expect("row");
        assert!(!local.committed);
    }

    #[test]
    fn rejects_short_rows_and_bad_flags() {
        assert!(parse_row("only-three\tfields\there").is_none());
        assert!(parse_row("role\tdest\tsource\tlicense\tmaybe").is_none());
    }

    #[test]
    fn rejects_parent_segments_in_dest() {
        let root = Path::new("E:\\repo");
        assert!(resolve_dest(root, "assets/../secrets.txt").is_none());
        assert_eq!(
            resolve_dest(root, "assets/kenney/road.glb"),
            Some(root.join("assets").join("kenney").join("road.glb"))
        );
    }
}
