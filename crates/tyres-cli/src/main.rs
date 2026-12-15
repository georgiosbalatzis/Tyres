mod data_build;
mod legacy_redirects;
mod merge;
mod pipeline;
mod serve;
mod ssg;

use std::path::PathBuf;
use std::process::Command;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "tyres-cli", about = "F1 Stories TYRES Rust CLI, SSG & Server")]
struct Cli {
    #[command(subcommand)]
    cmd: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Merge and validate data/generated + data/overrides → public/data/
    DataBuild {
        #[arg(long)]
        allow_fixtures: bool,
        #[arg(long, default_value = "public/data")]
        out: PathBuf,
    },
    /// Build full static site (data + WASM + CSS/fonts + prerendered pages & embeds)
    Build {
        #[arg(long, default_value = "dist")]
        out: PathBuf,
        #[arg(long)]
        skip_wasm: bool,
        #[arg(long)]
        dev_wasm: bool,
    },
    /// Build for f1-stories.gr/tyres/ (base /tyres/, same-origin links, OG + panel PNGs)
    BuildF1stories,
    /// Build legacy github.io redirect compatibility site from a built f1-stories.gr dir
    LegacyRedirects {
        build_dir: PathBuf,
        out_dir: PathBuf,
    },
    /// Serve a built static directory with Axum (supports GitHub Pages base path & 404.html)
    Serve {
        #[arg(long, default_value = "dist")]
        dir: PathBuf,
        #[arg(long, default_value_t = 4173)]
        port: u16,
        #[arg(long, default_value = "/")]
        base: String,
    },
    /// Discover and normalize new Pirelli F1 preview articles
    DataUpdate {
        #[arg(long)]
        since: Option<String>,
        #[arg(long, default_value_t = 40)]
        max: usize,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Refresh Formula1.com session schedules and Open-Meteo weekend weather
    WeekendUpdate,
    /// Import circuit geometry from bacinger/f1-circuits
    TrackImport {
        #[arg(long)]
        all: bool,
        upstream_id: Option<String>,
        track_id: Option<String>,
        name: Option<String>,
    },
    /// Generate review-sheet.html for unverified races
    DataReview,
    /// Mark an override record as verified
    DataVerify {
        id: String,
        #[arg(long)]
        by: String,
    },
    /// Verify all source article and preview graphic URLs respond HTTP < 400
    DataCheckSources,
    /// Check for asset drift against f1-stories.gr
    SiteCheck,
    /// Render OG social cards and static embed panel PNGs into <out>
    Og {
        #[arg(long, default_value = "dist")]
        out: PathBuf,
    },
}

fn repo_root() -> Result<PathBuf> {
    Ok(std::env::current_dir()?)
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let root = repo_root()?;

    match cli.cmd {
        Commands::DataBuild {
            allow_fixtures,
            out,
        } => {
            let out_dir = if out.is_absolute() {
                out
            } else {
                root.join(out)
            };
            let res = data_build::build_data(&data_build::BuildDataOptions {
                root,
                out_dir,
                allow_fixtures,
                write: true,
            })?;
            for w in &res.warnings {
                eprintln!("warn  {w}");
            }
            for p in &res.problems {
                eprintln!("error {p}");
            }
            println!(
                "data: {} race(s) published, latest = {}, {} excluded/problem(s)",
                res.records.len(),
                res.manifest.latest.as_deref().unwrap_or("none"),
                res.problems.len()
            );
        }
        Commands::Build {
            out,
            skip_wasm,
            dev_wasm,
        } => {
            let base = std::env::var("BASE_PATH").unwrap_or_else(|_| "/".into());
            let site_url = std::env::var("SITE_URL")
                .unwrap_or_else(|_| format!("http://localhost:5173{base}"));
            let same_origin = std::env::var("F1STORIES_BUILD").as_deref() == Ok("true");
            let out_dir = if out.is_absolute() {
                out
            } else {
                root.join(out)
            };
            ssg::build_site(&ssg::BuildSiteOptions {
                root,
                out_dir,
                base,
                site_url,
                same_origin,
                skip_wasm,
                dev_wasm,
            })?;
        }
        Commands::BuildF1stories => {
            let out_dir = root.join("dist");
            ssg::build_site(&ssg::BuildSiteOptions {
                root: root.clone(),
                out_dir: out_dir.clone(),
                base: "/tyres/".into(),
                site_url: "https://f1-stories.gr/tyres/".into(),
                same_origin: true,
                skip_wasm: false,
                dev_wasm: false,
            })?;
            let status = Command::new("npx")
                .args(["playwright", "install", "chromium"])
                .status()?;
            if !status.success() {
                bail!("playwright install chromium failed");
            }
            pipeline::render_og_images(&root, &out_dir, "/tyres/")?;
        }
        Commands::LegacyRedirects { build_dir, out_dir } => {
            let b = if build_dir.is_absolute() {
                build_dir
            } else {
                root.join(build_dir)
            };
            let o = if out_dir.is_absolute() {
                out_dir
            } else {
                root.join(out_dir)
            };
            let (pages, files) = legacy_redirects::write_site(&b, &o)?;
            println!(
                "Legacy compatibility site: {pages} pages (+ 404.html) → {}, {files} files in {}",
                legacy_redirects::TARGET,
                o.display()
            );
        }
        Commands::Serve { dir, port, base } => {
            let d = if dir.is_absolute() {
                dir
            } else {
                root.join(dir)
            };
            serve::serve(d, port, base).await?;
        }
        Commands::DataUpdate {
            since,
            max,
            url,
            dry_run,
        } => {
            pipeline::update_pirelli(&root, since, max, url, dry_run).await?;
        }
        Commands::WeekendUpdate => {
            pipeline::update_weekends(&root).await?;
        }
        Commands::TrackImport {
            all,
            upstream_id,
            track_id,
            name,
        } => {
            pipeline::import_track(&root, all, upstream_id, track_id, name).await?;
        }
        Commands::DataReview => {
            pipeline::review_sheet(&root)?;
        }
        Commands::DataVerify { id, by } => {
            pipeline::verify_race(&root, &id, &by)?;
        }
        Commands::DataCheckSources => {
            pipeline::check_sources(&root).await?;
        }
        Commands::SiteCheck => {
            pipeline::check_site(&root).await?;
        }
        Commands::Og { out } => {
            let base = std::env::var("BASE_PATH").unwrap_or_else(|_| "/".into());
            let out_dir = if out.is_absolute() {
                out
            } else {
                root.join(out)
            };
            pipeline::render_og_images(&root, &out_dir, &base)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tyres_core::ui::countdown::CALENDAR;

    #[test]
    fn merge_record_override_wins_and_reports_conflicts() {
        let g = json!({ "round": 9, "race": { "name": "Qatar", "location": "Lusail" }, "validation": { "status": "needs-review" } });
        let o = json!({ "round": 22, "race": { "location": null }, "validation": { "status": "verified" } });
        let res = merge::merge_record(Some(&g), Some(&o));
        assert_eq!(res.value["round"], 22);
        assert_eq!(res.value["race"]["name"], "Qatar");
        assert!(res.value["race"]["location"].is_null());
        assert_eq!(res.conflicts.len(), 2);
    }

    #[test]
    fn calendar_round_reconciliation_matches_2026_qatar() {
        let dates = vec![
            "2026-11-27".into(),
            "2026-11-28".into(),
            "2026-11-29".into(),
        ];
        assert_eq!(
            data_build::calendar_round_for_weekend(2026, Some(&dates), CALENDAR),
            Some(22)
        );
    }

    #[test]
    fn legacy_redirect_pages_preserve_canonical_and_noindex() {
        let r = legacy_redirects::Route {
            route: "2026/austin/".into(),
            noindex: false,
        };
        let html = legacy_redirects::page_for(&r);
        assert!(
            html.contains(
                r#"<link rel="canonical" href="https://f1-stories.gr/tyres/2026/austin/">"#
            )
        );
        assert!(!html.contains("noindex"));

        let emb = legacy_redirects::Route {
            route: "embed/el/2026/austin/compounds/".into(),
            noindex: true,
        };
        assert!(
            legacy_redirects::page_for(&emb).contains(r#"<meta name="robots" content="noindex">"#)
        );

        let nf = legacy_redirects::not_found_page(&[
            legacy_redirects::Route {
                route: "".into(),
                noindex: false,
            },
            r,
        ]);
        assert!(nf.contains(r#""2026/austin/""#));
        assert!(nf.contains(r#"<meta name="robots" content="noindex">"#));
    }
}
