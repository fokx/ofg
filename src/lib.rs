pub mod archive;
pub mod cache;
pub mod cli;
pub mod config;
pub mod detect;
pub mod error;
pub mod extractor;
pub mod output;
pub mod search;

use std::sync::atomic::Ordering;

use cache::ExtractionCache;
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

    if let Some(shell) = cli.completions {
        let mut cmd = <Cli as clap::CommandFactory>::command();
        clap_complete::generate(shell, &mut cmd, "ofg", &mut std::io::stdout());
        return Ok(0);
    }

    let config = SearchConfig::from_cli(cli)?;
    let matcher = search::build_matcher(&config)?;
    let output = OutputWriter::new(config.color, config.json);
    let cache = if config.use_cache {
        ExtractionCache::open_default()
    } else {
        None
    };
    let stats = SearchStats::new();

    if config.search_stdin {
        search::search_stdin(&config, &matcher, &output, &stats)?;
    } else {
        search::search_paths(&config, &matcher, &output, cache.as_ref(), &stats)?;
    }

    let elapsed = stats.start.map(|t| t.elapsed()).unwrap_or_default();
    if config.json && !config.quiet {
        output.print_json_summary(&stats, elapsed);
    }
    if config.stats {
        output.print_stats(&stats, elapsed);
    }

    if stats.total_matches.load(Ordering::Relaxed) > 0 {
        Ok(0)
    } else {
        Ok(1)
    }
}
