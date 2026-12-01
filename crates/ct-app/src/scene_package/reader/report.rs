//! Ordered admission diagnostics shared by the manifest and archive stages of every reader profile.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Refusal,
    Warning,
    Info,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub code: String,
    pub pointer: String,
    pub message: String,
    pub severity: Severity,
    /// What the message names that is not prose of this reader: a feature or an id
    /// of the package, a path, an error in the words of the operating system. For a
    /// reader that says the issue in the person's language and cannot take these
    /// out of the English message.
    pub values: Vec<String>,
}

impl Issue {
    pub fn error(code: &str, pointer: &str, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, code, pointer, message)
    }
    pub fn refusal(code: &str, pointer: &str, message: impl Into<String>) -> Self {
        Self::new(Severity::Refusal, code, pointer, message)
    }
    pub fn warning(code: &str, pointer: &str, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, code, pointer, message)
    }
    pub fn info(code: &str, pointer: &str, message: impl Into<String>) -> Self {
        Self::new(Severity::Info, code, pointer, message)
    }
    fn new(severity: Severity, code: &str, pointer: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            pointer: pointer.into(),
            message: message.into(),
            severity,
            values: Vec::new(),
        }
    }
    /// The same issue with what its message names (see [`Issue::values`]).
    pub fn with(mut self, values: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.values = values.into_iter().map(Into::into).collect();
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub valid: bool,
    pub accepted: bool,
    pub issues: Vec<Issue>,
    pub not_performed: Vec<String>,
}

impl Report {
    pub fn accepted() -> Self {
        Self {
            valid: true,
            accepted: true,
            issues: Vec::new(),
            not_performed: Vec::new(),
        }
    }
    pub fn blocked(issue: Issue) -> Self {
        let mut report = Self::accepted();
        report.push(issue);
        report
    }
    pub fn push(&mut self, issue: Issue) {
        match issue.severity {
            Severity::Error => {
                self.valid = false;
                self.accepted = false;
            }
            Severity::Refusal => self.accepted = false,
            Severity::Warning | Severity::Info => {}
        }
        self.issues.push(issue);
    }
}
