//! `cinetake-cli word-timing-predictions FREEZE PROJECT OUTPUT`: a read-only
//! developer command for the word-timing acceptance tools. It reads the held-out
//! windows of a freeze record and the saved transcripts of a project, and writes a
//! new prediction file. It never saves the project and never replaces a file.

use std::io::Write;
use std::path::Path;

use ct_model::Project;

use crate::transcription_review::transcripts::prediction_export;

pub const SUBCOMMAND: &str = "word-timing-predictions";
const USAGE: &str = "usage: cinetake-cli word-timing-predictions FREEZE PROJECT OUTPUT";

pub fn run(args: &[String]) -> i32 {
    let [freeze, project, output] = args else {
        eprintln!("{USAGE}");
        return 2;
    };
    match export(Path::new(freeze), Path::new(project), Path::new(output)) {
        Ok(count) => {
            println!("wrote predictions for {count} clips to {output}");
            0
        }
        Err(error) => {
            eprintln!("error: {error}");
            2
        }
    }
}

fn export(freeze: &Path, project: &Path, output: &Path) -> Result<usize, String> {
    let bytes = std::fs::read(freeze)
        .map_err(|error| format!("cannot read {}: {error}", freeze.display()))?;
    let windows = prediction_export::windows(&bytes)?;
    let project = Project::load(project)
        .map_err(|error| format!("cannot open {}: {error}", project.display()))?;
    let value = prediction_export::predictions(&project, &windows)?;
    let mut text = serde_json::to_vec_pretty(&value).map_err(|error| error.to_string())?;
    text.push(b'\n');
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|error| format!("cannot create {}: {error}", output.display()))?;
    file.write_all(&text)
        .map_err(|error| format!("cannot write {}: {error}", output.display()))?;
    Ok(windows.len())
}
