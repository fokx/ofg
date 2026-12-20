use std::fs;
use std::io::Write;
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

fn ofg() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ofg"))
}

fn run_ofg(args: &[&str], dir: &TempDir) -> Output {
    ofg()
        .args(args)
        .current_dir(dir.path())
        .output()
        .expect("failed to execute ofg")
}

fn make_fixture() -> TempDir {
    let dir = TempDir::new().unwrap();
    // Create .git so `ignore` crate activates .gitignore rules by default.
    fs::create_dir(dir.path().join(".git")).unwrap();
    fs::write(dir.path().join(".gitignore"), "ignored.txt\nbuild/\n").unwrap();

    fs::write(
        dir.path().join("notes.txt"),
        "alpha line\nQ3 budget forecast here\nbeta line\ngamma line\ndelta budget line\n",
    )
    .unwrap();

    fs::write(dir.path().join("ignored.txt"), "Q3 budget forecast ignored\n").unwrap();
    fs::create_dir(dir.path().join("build")).unwrap();
    fs::write(
        dir.path().join("build/out.txt"),
        "budget forecast in build\n",
    )
    .unwrap();

    fs::write(dir.path().join(".hidden.txt"), "secret budget token\n").unwrap();

    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::write(
        dir.path().join("sub/page.html"),
        "<!DOCTYPE html><html><head><script>var x = 'budget script';</script></head><body><h1>Overview</h1><p>The Q3 budget forecast is ready.</p></body></html>",
    )
    .unwrap();
    fs::write(
        dir.path().join("sub/deep.htm"),
        "<html><body><p>Another Budget item</p></body></html>",
    )
    .unwrap();

    // Binary file containing NUL bytes
    fs::write(dir.path().join("blob.bin"), b"budget\x00\x01\x02binary").unwrap();

    // UTF-16 LE BOM text file
    let mut u16_bytes = vec![0xFF, 0xFE];
    for unit in "UTF16 budget forecast\n".encode_utf16() {
        u16_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(dir.path().join("utf16.txt"), u16_bytes).unwrap();

    dir
}

#[test]
fn searches_txt_html_and_utf16_respecting_gitignore_and_skipping_binary() {
    let dir = make_fixture();
    let out = run_ofg(&["-n", "--color", "never", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));

    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("notes.txt"));
    assert!(stdout.contains("2:Q3 budget forecast here"));
    assert!(stdout.contains("sub/page.html"));
    assert!(stdout.contains("Q3 budget forecast is ready."));
    assert!(stdout.contains("utf16.txt"));
    assert!(stdout.contains("1:UTF16 budget forecast"));

    // Should respect .gitignore, skip hidden, skip binary, strip <script>.
    assert!(!stdout.contains("ignored.txt"));
    assert!(!stdout.contains("build/out.txt"));
    assert!(!stdout.contains(".hidden.txt"));
    assert!(!stdout.contains("blob.bin"));
    assert!(!stdout.contains("budget script"));
}

#[test]
fn no_ignore_and_hidden_flags() {
    let dir = make_fixture();

    let out = run_ofg(&["--no-ignore", "-l", "budget", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("ignored.txt"));
    assert!(stdout.contains("build/out.txt"));
    assert!(!stdout.contains(".hidden.txt"));

    let out = run_ofg(&["--hidden", "-l", "secret budget", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(".hidden.txt"));
}

#[test]
fn case_fixed_word_invert_flags() {
    let dir = make_fixture();
    fs::write(
        dir.path().join("regex.txt"),
        "a+b is literal\naaab is regex\nBudget word\nBudgeted word\n",
    )
    .unwrap();

    // -i
    let out = run_ofg(&["-i", "-c", "budget", "sub/deep.htm"], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains(":1"));

    // -S smart case (lowercase matches mixed, uppercase is sensitive)
    let out = run_ofg(&["-S", "budget", "sub/deep.htm"], &dir);
    assert_eq!(out.status.code(), Some(0));
    let out = run_ofg(&["-S", "BUDGET", "sub/deep.htm"], &dir);
    assert_eq!(out.status.code(), Some(1));

    // -s overrides -i
    let out = run_ofg(&["-i", "-s", "budget", "sub/deep.htm"], &dir);
    assert_eq!(out.status.code(), Some(1));

    // -F fixed strings
    let out = run_ofg(&["-F", "-c", "a+b", "regex.txt"], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "regex.txt:1");

    // -w word boundary
    let out = run_ofg(&["-w", "-c", "Budget", "regex.txt"], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "regex.txt:1");

    // -v invert match
    let out = run_ofg(&["-v", "-c", "Budget", "regex.txt"], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "regex.txt:2");
}

#[test]
fn context_flags_abc() {
    let dir = make_fixture();

    let out = run_ofg(&["-n", "-B", "1", "-A", "1", "--color", "never", "Q3 budget", "notes.txt"], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("1-alpha line"));
    assert!(stdout.contains("2:Q3 budget forecast here"));
    assert!(stdout.contains("3-beta line"));

    let out = run_ofg(&["-n", "-C", "1", "--color", "never", "gamma", "notes.txt"], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("3-beta line"));
    assert!(stdout.contains("4:gamma line"));
    assert!(stdout.contains("5-delta budget line"));
}

#[test]
fn glob_type_and_max_depth_filters() {
    let dir = make_fixture();

    let out = run_ofg(&["-l", "-g", "*.txt", "-g", "!utf16.txt", "budget", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("notes.txt"));
    assert!(!stdout.contains("utf16.txt"));
    assert!(!stdout.contains("sub/page.html"));

    let out = run_ofg(&["-l", "-t", "html", "budget", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("sub/page.html"));
    assert!(!stdout.contains("notes.txt"));

    let out = run_ofg(&["-l", "-T", "html", "budget", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("notes.txt"));
    assert!(!stdout.contains("sub/page.html"));

    let out = run_ofg(&["-l", "--max-depth", "1", "budget", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("notes.txt"));
    assert!(!stdout.contains("sub/page.html"));
}

#[test]
fn quiet_stats_list_formats_and_stdin() {
    let dir = make_fixture();

    let out = run_ofg(&["-q", "budget", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty());

    let out = run_ofg(&["--stats", "-l", "budget", "notes.txt"], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("matches"));
    assert!(stderr.contains("files scanned"));

    let out = run_ofg(&["--list-formats"], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("txt"));
    assert!(stdout.contains("html"));

    // Piped stdin search
    let mut child = ofg()
        .args(["-n", "--color", "never", "hello"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"first line\nhello from stdin\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("2:hello from stdin"));
}

#[test]
fn exit_codes_zero_one_two() {
    let dir = make_fixture();

    // 0: match found
    assert_eq!(run_ofg(&["budget", "notes.txt"], &dir).status.code(), Some(0));
    // 1: no match
    assert_eq!(
        run_ofg(&["nonexistent_token_xyz", "notes.txt"], &dir)
            .status
            .code(),
        Some(1)
    );
    // 2: invalid regex
    assert_eq!(
        run_ofg(&["[unclosed", "notes.txt"], &dir).status.code(),
        Some(2)
    );
    // 2: invalid flag
    assert_eq!(run_ofg(&["--no-such-flag", "x"], &dir).status.code(), Some(2));
    // 2: nonexistent explicit path
    assert_eq!(
        run_ofg(&["budget", "does_not_exist_12345.txt"], &dir)
            .status
            .code(),
        Some(2)
    );
    // 2: unknown type
    assert_eq!(
        run_ofg(&["-t", "bogus", "budget", "."], &dir).status.code(),
        Some(2)
    );
}
