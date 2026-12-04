//! Console companion of the editor for scripts. The editor itself is a GUI program in
//! release builds, so shells neither wait for it nor capture its output; this one is a
//! normal console program with the same command line export.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--mcp") => {
            if args.len() != 1 {
                eprintln!("--mcp does not accept command-line credentials or other arguments.");
                std::process::exit(2);
            }
            std::process::exit(ct_app::automation::mcp::run_stdio());
        }
        // Not a command for people: the editor starts this in a confined process
        // to check the media of a Scene Package and write its editing copies.
        Some(ct_app::scene_package::project::confined::SUBCOMMAND) => {
            std::process::exit(ct_app::scene_package::project::confined::child::main());
        }
        Some("export") => {
            env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
                .init();
            std::process::exit(ct_app::cli::run_export(&args[1..]));
        }
        // Developer command for the word-timing acceptance tools; read-only.
        Some(ct_app::cli::word_timing::SUBCOMMAND) => {
            std::process::exit(ct_app::cli::word_timing::run(&args[1..]));
        }
        Some("--help" | "-h") | None => {
            println!(
                "{}\n\n{}\n\n--mcp\n  Serve local automation over MCP stdio (2025-11-25).\n  Requires an explicitly enabled app session and CT_AUTOMATION_PIPE / CT_AUTOMATION_TOKEN in the child environment.",
                ct_brand::display_title(),
                ct_app::cli::USAGE
            );
        }
        Some(other) => {
            eprintln!("error: unknown command '{other}'\n\n{}", ct_app::cli::USAGE);
            std::process::exit(2);
        }
    }
}
