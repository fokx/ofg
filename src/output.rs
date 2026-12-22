use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use termcolor::{Buffer, BufferWriter, Color, ColorSpec, StandardStream, WriteColor};

use crate::config::SearchConfig;
use crate::detect::FileFormat;
use crate::error::FileWarning;
use crate::extractor::Location;
use crate::search::{SearchStats, UnitMatches};

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum JsonLocation<'a> {
    Line,
    Page { number: u32 },
    Slide { number: u32, is_notes: bool },
    SheetRow { sheet: &'a str, row: u32 },
    Paragraph { number: u32 },
}

impl<'a> From<&'a Location> for JsonLocation<'a> {
    fn from(loc: &'a Location) -> Self {
        match loc {
            Location::Line => JsonLocation::Line,
            Location::Page(n) => JsonLocation::Page { number: *n },
            Location::Slide { number, is_notes } => JsonLocation::Slide {
                number: *number,
                is_notes: *is_notes,
            },
            Location::SheetRow { sheet, row } => JsonLocation::SheetRow { sheet, row: *row },
            Location::Paragraph(n) => JsonLocation::Paragraph { number: *n },
        }
    }
}

#[derive(Serialize)]
struct JsonSubmatch {
    start: usize,
    end: usize,
}

#[derive(Serialize)]
struct JsonMatchEvent<'a> {
    #[serde(rename = "type")]
    event_type: &'static str,
    path: &'a str,
    format: &'static str,
    location: JsonLocation<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    line_number: Option<u64>,
    text: &'a str,
    submatches: Vec<JsonSubmatch>,
}

#[derive(Serialize)]
struct JsonContextEvent<'a> {
    #[serde(rename = "type")]
    event_type: &'static str,
    path: &'a str,
    format: &'static str,
    location: JsonLocation<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    line_number: Option<u64>,
    text: &'a str,
}

#[derive(Serialize)]
struct JsonWarningEvent<'a> {
    #[serde(rename = "type")]
    event_type: &'static str,
    path: &'a str,
    message: &'a str,
}

#[derive(Serialize)]
struct JsonSummaryEvent {
    #[serde(rename = "type")]
    event_type: &'static str,
    files_scanned: usize,
    files_matched: usize,
    matches: usize,
    elapsed_ms: u64,
}

pub struct OutputWriter {
    stdout: Mutex<BufferWriter>,
    stderr: Mutex<StandardStream>,
    has_printed_any: AtomicBool,
    colorize: bool,
    json: bool,
}

impl OutputWriter {
    pub fn new(color: termcolor::ColorChoice, json: bool) -> Self {
        let colorize = if json {
            false
        } else {
            match color {
                termcolor::ColorChoice::Always | termcolor::ColorChoice::AlwaysAnsi => true,
                termcolor::ColorChoice::Never => false,
                termcolor::ColorChoice::Auto => std::io::IsTerminal::is_terminal(&std::io::stdout()),
            }
        };
        Self {
            stdout: Mutex::new(BufferWriter::stdout(color)),
            stderr: Mutex::new(StandardStream::stderr(color)),
            has_printed_any: AtomicBool::new(false),
            colorize,
            json,
        }
    }

    pub fn new_buffer(&self) -> Buffer {
        let guard = self.stdout.lock().expect("stdout mutex poisoned");
        guard.buffer()
    }

    pub fn flush_buffer(&self, buf: &Buffer) {
        if buf.is_empty() {
            return;
        }
        let guard = self.stdout.lock().expect("stdout mutex poisoned");
        let _ = guard.print(buf);
    }

    pub fn write_file_matches(
        &self,
        buf: &mut Buffer,
        path: Option<&str>,
        format: FileFormat,
        unit_matches: &[UnitMatches],
        total_count: usize,
        config: &SearchConfig,
    ) {
        if config.quiet {
            return;
        }

        if self.json {
            let path_str = path.unwrap_or("<stdin>");
            let fmt_str = format.as_str();
            for unit in unit_matches {
                for line in &unit.lines {
                    if line.is_context {
                        let event = JsonContextEvent {
                            event_type: "context",
                            path: path_str,
                            format: fmt_str,
                            location: JsonLocation::from(&unit.location),
                            line_number: line.line_number,
                            text: &line.text,
                        };
                        if let Ok(json_line) = serde_json::to_string(&event) {
                            let _ = writeln!(buf, "{json_line}");
                        }
                    } else {
                        let submatches = line
                            .submatches
                            .iter()
                            .map(|&(start, end)| JsonSubmatch { start, end })
                            .collect();
                        let event = JsonMatchEvent {
                            event_type: "match",
                            path: path_str,
                            format: fmt_str,
                            location: JsonLocation::from(&unit.location),
                            line_number: line.line_number,
                            text: &line.text,
                            submatches,
                        };
                        if let Ok(json_line) = serde_json::to_string(&event) {
                            let _ = writeln!(buf, "{json_line}");
                        }
                    }
                }
            }
            return;
        }

        if config.files_with_matches {
            if let Some(p) = path {
                write_colored(buf, p, Color::Magenta, false, self.colorize);
                let _ = writeln!(buf);
            }
            return;
        }

        if config.count {
            if let Some(p) = path {
                write_colored(buf, p, Color::Magenta, false, self.colorize);
                let _ = writeln!(buf, ":{total_count}");
            } else {
                let _ = writeln!(buf, "{total_count}");
            }
            return;
        }

        if let Some(p) = path {
            let already = self.has_printed_any.swap(true, Ordering::Relaxed);
            if already {
                let _ = writeln!(buf);
            }
            write_colored(buf, p, Color::Magenta, false, self.colorize);
            let _ = writeln!(buf);
        }

        for unit in unit_matches {
            for line in &unit.lines {
                if line.break_before {
                    let _ = writeln!(buf, "--");
                }

                let sep = if line.is_context { '-' } else { ':' };
                match &unit.location {
                    Location::Line => {
                        if config.show_line_numbers {
                            if let Some(ln) = line.line_number {
                                write_colored(
                                    buf,
                                    &ln.to_string(),
                                    Color::Green,
                                    false,
                                    self.colorize,
                                );
                                let _ = write!(buf, "{sep}");
                            }
                        }
                    }
                    Location::Page(p) => {
                        write_colored(buf, &format!("[Page {p}] "), Color::Cyan, false, self.colorize);
                    }
                    Location::Slide { number, is_notes } => {
                        let label = if *is_notes {
                            format!("[Slide {number} Notes] ")
                        } else {
                            format!("[Slide {number}] ")
                        };
                        write_colored(buf, &label, Color::Cyan, false, self.colorize);
                    }
                    Location::SheetRow { sheet, row } => {
                        write_colored(
                            buf,
                            &format!("[Sheet: {sheet}, Row {row}] "),
                            Color::Cyan,
                            false,
                            self.colorize,
                        );
                    }
                    Location::Paragraph(p) => {
                        write_colored(
                            buf,
                            &format!("[Paragraph {p}] "),
                            Color::Cyan,
                            false,
                            self.colorize,
                        );
                    }
                }

                if self.colorize && !line.is_context && !line.submatches.is_empty() {
                    write_highlighted_line(buf, &line.text, &line.submatches);
                } else {
                    let _ = write!(buf, "{}", line.text);
                }
                let _ = writeln!(buf);
            }
        }
    }

    pub fn emit_warning(&self, warning: &FileWarning, verbose: bool, quiet: bool) {
        if self.json {
            if quiet {
                return;
            }
            let event = JsonWarningEvent {
                event_type: "warning",
                path: &warning.path,
                message: &warning.message,
            };
            if let Ok(line) = serde_json::to_string(&event) {
                let guard = self.stdout.lock().expect("stdout mutex poisoned");
                let mut buf = guard.buffer();
                let _ = writeln!(buf, "{line}");
                let _ = guard.print(&buf);
            }
        } else if verbose {
            self.print_warning(warning);
        }
    }

    pub fn print_json_summary(&self, stats: &SearchStats, elapsed: Duration) {
        let event = JsonSummaryEvent {
            event_type: "summary",
            files_scanned: stats.files_scanned.load(Ordering::Relaxed),
            files_matched: stats.files_matched.load(Ordering::Relaxed),
            matches: stats.total_matches.load(Ordering::Relaxed),
            elapsed_ms: elapsed.as_millis() as u64,
        };
        if let Ok(line) = serde_json::to_string(&event) {
            let guard = self.stdout.lock().expect("stdout mutex poisoned");
            let mut buf = guard.buffer();
            let _ = writeln!(buf, "{line}");
            let _ = guard.print(&buf);
        }
    }

    pub fn print_warning(&self, warning: &FileWarning) {
        let mut stderr = self.stderr.lock().expect("stderr mutex poisoned");
        let _ = writeln!(stderr, "ofg: warning: {warning}");
    }

    pub fn print_stats(&self, stats: &SearchStats, elapsed: Duration) {
        let mut stderr = self.stderr.lock().expect("stderr mutex poisoned");
        let _ = writeln!(
            stderr,
            "\n{} matches\n{} matched files\n{} files scanned\n{:.3}s elapsed",
            stats.total_matches.load(Ordering::Relaxed),
            stats.files_matched.load(Ordering::Relaxed),
            stats.files_scanned.load(Ordering::Relaxed),
            elapsed.as_secs_f64(),
        );
    }
}

fn write_colored(buf: &mut Buffer, text: &str, color: Color, bold: bool, colorize: bool) {
    if colorize {
        let mut spec = ColorSpec::new();
        spec.set_fg(Some(color)).set_bold(bold);
        let _ = buf.set_color(&spec);
        let _ = write!(buf, "{text}");
        let _ = buf.reset();
    } else {
        let _ = write!(buf, "{text}");
    }
}

fn write_highlighted_line(buf: &mut Buffer, text: &str, submatches: &[(usize, usize)]) {
    let bytes = text.as_bytes();
    let mut last = 0usize;
    let mut spec = ColorSpec::new();
    spec.set_fg(Some(Color::Red)).set_bold(true);

    for &(start, end) in submatches {
        let start = start.min(bytes.len());
        let end = end.min(bytes.len());
        if start < last || end <= start {
            continue;
        }
        let _ = buf.write_all(&bytes[last..start]);
        let _ = buf.set_color(&spec);
        let _ = buf.write_all(&bytes[start..end]);
        let _ = buf.reset();
        last = end;
    }
    let _ = buf.write_all(&bytes[last..]);
}

pub fn print_supported_formats() {
    println!("Supported formats:");
    println!("  txt    Plain text (.txt, .md, .csv, .log, etc.)      [aliases: txt, text]");
    println!("  html   HTML documents (.html, .htm, .xhtml)           [aliases: html, htm, xhtml]");
    println!("  docx   Word OOXML (.docx, .docm, .dotx, .dotm)        [aliases: docx, office, ooxml]");
    println!("  xlsx   Excel OOXML (.xlsx, .xlsm, .xltx, .xltm, etc.) [aliases: xlsx, office, ooxml]");
    println!("  pptx   PowerPoint OOXML (.pptx, .pptm, .potx, etc.)   [aliases: pptx, office, ooxml]");
    println!("  doc    Legacy Word binary (.doc, .dot)                [aliases: doc, office, ole2]");
    println!("  xls    Legacy Excel binary (.xls, .xlt, .xla)         [aliases: xls, office, ole2]");
    println!("  ppt    Legacy PowerPoint binary (.ppt, .pot, .pps)    [aliases: ppt, office, ole2]");
    println!("  pdf    PDF documents (.pdf)                           [aliases: pdf]");
    println!("  zip    ZIP archives (.zip)                            [aliases: zip, archive]");
    println!("  7z     7-Zip archives (.7z)                           [aliases: 7z, sevenz, archive]");
    println!("  rar    RAR archives (.rar)                            [aliases: rar, archive]");
}
