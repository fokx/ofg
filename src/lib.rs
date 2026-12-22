pub mod archive;
pub mod cli;
pub mod config;
pub mod detect;
pub mod error;
pub mod extractor;
pub mod output;
pub mod search;

use std::sync::atomic::Ordering;

use cli::Cli;
use config::SearchConfig;
use error::CliError;
use output::OutputWriter;
use search::SearchStats;

pub fn run(cli: Cli) -> Result<u8, CliError> {
    if cli.list_formats {
        output::print_supported_formats();
        return Ok(0);
    }

    let config = SearchConfig::from_cli(cli)?;
    let matcher = search::build_matcher(&config)?;
    let output = OutputWriter::new(config.color);
    let stats = SearchStats::new();

    if config.search_stdin {
        search::search_stdin(&config, &matcher, &output, &stats)?;
    } else {
        search::search_paths(&config, &matcher, &output, &stats)?;
    }

    if config.stats {
        let elapsed = stats.start.map(|t| t.elapsed()).unwrap_or_default();
        output.print_stats(&stats, elapsed);
    }

    if stats.total_matches.load(Ordering::Relaxed) > 0 {
        Ok(0)
    } else {
        Ok(1)
    }
}
