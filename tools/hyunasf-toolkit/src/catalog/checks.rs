//! The "Verileri denetle" summary: the findings of the checking tools grouped so a person can read them. Pure: takes
//! the tools' findings ([`hyunasf_tools::issues::Issue`]) and produces sections with counts, a traffic light status and
//! groups of similar findings.

use hyunasf_tools::issues::{Issue, Severity};

/// The traffic light of a section or of the whole check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HealthStatus {
    /// No errors, no warnings.
    Healthy,
    /// Warnings only.
    NeedsAttention,
    /// At least one error.
    Broken,
}

impl HealthStatus {
    pub fn from_counts(errors: usize, warnings: usize) -> Self {
        match (errors, warnings) {
            (0, 0) => Self::Healthy,
            (0, _) => Self::NeedsAttention,
            _ => Self::Broken,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Healthy => "Sorun yok",
            Self::NeedsAttention => "Gözden geçirilmeli",
            Self::Broken => "Sorun var",
        }
    }
}

/// Findings that say the same thing about different places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueGroup {
    pub severity: Severity,
    /// The shared message with the varying parts replaced by `…`.
    pub title: String,
    /// (location, full message) of every finding in the group.
    pub occurrences: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckSection {
    pub title: String,
    /// What was checked, in plain words.
    pub description: String,
    pub errors: usize,
    pub warnings: usize,
    pub notes: usize,
    pub groups: Vec<IssueGroup>,
    /// Why the check could not run, when it could not.
    pub failure: Option<String>,
}

impl CheckSection {
    pub fn new(title: &str, description: &str, issues: &[Issue]) -> Self {
        let count = |severity: Severity| issues.iter().filter(|issue| issue.severity == severity).count();
        Self {
            title: title.to_string(),
            description: description.to_string(),
            errors: count(Severity::Error),
            warnings: count(Severity::Warning),
            notes: count(Severity::Info),
            groups: group_issues(issues),
            failure: None,
        }
    }

    pub fn failed(title: &str, description: &str, failure: String) -> Self {
        Self { title: title.to_string(), description: description.to_string(), errors: 0, warnings: 0, notes: 0, groups: Vec::new(), failure: Some(failure) }
    }

    pub fn status(&self) -> HealthStatus {
        if self.failure.is_some() { HealthStatus::Broken } else { HealthStatus::from_counts(self.errors, self.warnings) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckSummary {
    pub sections: Vec<CheckSection>,
}

impl CheckSummary {
    pub fn status(&self) -> HealthStatus {
        self.sections.iter().map(CheckSection::status).max().unwrap_or(HealthStatus::Healthy)
    }

    pub fn errors(&self) -> usize {
        self.sections.iter().map(|section| section.errors + usize::from(section.failure.is_some())).sum()
    }

    pub fn warnings(&self) -> usize {
        self.sections.iter().map(|section| section.warnings).sum()
    }

    pub fn notes(&self) -> usize {
        self.sections.iter().map(|section| section.notes).sum()
    }
}

/// What a severity means, for people who do not know the tools.
pub fn severity_explanation(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "Sunucu bu veriyi reddeder, yok sayar ya da çöker. Düzeltilmesi gerekir.",
        Severity::Warning => "Büyük olasılıkla bir hata, ama oyun çalışmaya devam eder.",
        Severity::Info => "Bilmekte fayda var; bir şey yapmak gerekmez.",
    }
}

pub fn severity_title(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "Hata",
        Severity::Warning => "Uyarı",
        Severity::Info => "Not",
    }
}

/// The flag names of a loader message: the quoted words inside its `[...]` list, re-quoted with `'`.
fn quoted_flags(message: &str) -> String {
    let list = message.split_once('[').and_then(|(_, rest)| rest.rsplit_once(']')).map_or("", |(list, _)| list);
    let flags: Vec<String> = list.split(['"', ',', ' ']).filter(|flag| !flag.is_empty()).map(|flag| format!("'{flag}'")).collect();
    flags.join(", ")
}

/// A finding in plain Turkish. The server's proto loader reports in English (`unknown mob AI flag ["FALL"] ignored`);
/// those sentences are rewritten, everything else is passed on unchanged.
pub fn plain_message(message: &str) -> String {
    let text = message.strip_prefix("yükleyici: ").unwrap_or(message);
    let kinds = [("unknown mob AI flag", "canavar davranış bayrağı"), ("unknown mob race flag", "canavar ırk bayrağı"), ("unknown mob immune flag", "canavar bağışıklık bayrağı")];
    for (english, turkish) in kinds {
        if text.starts_with(english) {
            return format!("Sunucunun tanımadığı {turkish}: {} (yok sayılır)", quoted_flags(text));
        }
    }
    if let Some(rest) = text.strip_prefix("column ")
        && rest.contains("unknown flag")
    {
        let column = rest.split_once('(').and_then(|(_, after)| after.split_once(')')).map_or("?", |(name, _)| name);
        return format!("'{column}' sütununda sunucunun tanımadığı bayrak: {} (yok sayılır)", quoted_flags(text));
    }
    message.to_string()
}

/// The message with numbers and quoted names replaced by `…`, so findings of one kind share a key.
pub fn message_pattern(message: &str) -> String {
    let mut pattern = String::with_capacity(message.len());
    let mut characters = message.chars().peekable();
    let push_ellipsis = |pattern: &mut String| {
        if !pattern.ends_with('…') {
            pattern.push('…');
        }
    };
    while let Some(character) = characters.next() {
        if character == '\'' {
            // Skip to the closing quote (an unclosed quote swallows the rest, which is fine for a key).
            for inner in characters.by_ref() {
                if inner == '\'' {
                    break;
                }
            }
            push_ellipsis(&mut pattern);
        } else if character.is_ascii_digit() {
            while characters.peek().is_some_and(|next| next.is_ascii_digit()) {
                characters.next();
            }
            push_ellipsis(&mut pattern);
        } else {
            pattern.push(character);
        }
    }
    pattern
}

/// Groups by severity and message pattern; errors first, larger groups first inside a severity.
pub fn group_issues(issues: &[Issue]) -> Vec<IssueGroup> {
    let mut groups: Vec<IssueGroup> = Vec::new();
    for issue in issues {
        let message = plain_message(&issue.message);
        let title = message_pattern(&message);
        let occurrence = (issue.location.clone(), message);
        match groups.iter_mut().find(|group| group.severity == issue.severity && group.title == title) {
            Some(group) => group.occurrences.push(occurrence),
            None => groups.push(IssueGroup { severity: issue.severity, title, occurrences: vec![occurrence] }),
        }
    }
    groups.sort_by(|left, right| left.severity.cmp(&right.severity).then_with(|| right.occurrences.len().cmp(&left.occurrences.len())));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_messages_are_put_into_plain_turkish() {
        assert_eq!(plain_message("yükleyici: unknown mob AI flag [\"REFLECT\", \"FALL\"] ignored"), "Sunucunun tanımadığı canavar davranış bayrağı: 'REFLECT', 'FALL' (yok sayılır)");
        assert_eq!(plain_message("yükleyici: unknown mob race flag [\"SUNGMAHEE\"] ignored"), "Sunucunun tanımadığı canavar ırk bayrağı: 'SUNGMAHEE' (yok sayılır)");
        assert_eq!(plain_message("yükleyici: column 5 (ANTI_FLAG): unknown flag(s) [\"ANTI_CHANGELOOK\"] ignored"), "'ANTI_FLAG' sütununda sunucunun tanımadığı bayrak: 'ANTI_CHANGELOOK' (yok sayılır)");
        assert_eq!(plain_message("vnum 5 için mob_names.txt kaydı yok"), "vnum 5 için mob_names.txt kaydı yok");
        // Different flags of one kind share a group title.
        assert_eq!(message_pattern(&plain_message("unknown mob AI flag [\"A\"] ignored")), message_pattern(&plain_message("unknown mob AI flag [\"B\"] ignored")));
    }

    fn issue(severity: Severity, location: &str, message: &str) -> Issue {
        Issue::new(severity, location, message)
    }

    #[test]
    fn patterns_hide_numbers_and_quoted_names() {
        assert_eq!(message_pattern("vnum 51998 iki kez tanımlı (satır 9141)"), "vnum … iki kez tanımlı (satır …)");
        assert_eq!(message_pattern("'attacked' sunucunun bildiği bir olay değil"), "… sunucunun bildiği bir olay değil");
        assert_eq!(message_pattern("'a' 12"), "… …");
    }

    #[test]
    fn issues_are_grouped_and_counted() {
        let issues = [
            issue(Severity::Warning, "mob_proto.txt:5", "vnum 5 için isim yok"),
            issue(Severity::Error, "item_proto.txt:9", "vnum 51998 iki kez tanımlı"),
            issue(Severity::Warning, "mob_proto.txt:9", "vnum 9 için isim yok"),
            issue(Severity::Info, "x", "not"),
        ];
        let section = CheckSection::new("Eşyalar", "açıklama", &issues);
        assert_eq!((section.errors, section.warnings, section.notes), (1, 2, 1));
        assert_eq!(section.status(), HealthStatus::Broken);
        assert_eq!(section.groups.len(), 3);
        assert_eq!(section.groups[0].severity, Severity::Error);
        assert_eq!(section.groups[1].occurrences.len(), 2);
        assert_eq!(section.groups[1].title, "vnum … için isim yok");
    }

    #[test]
    fn summary_takes_the_worst_status() {
        let healthy = CheckSection::new("a", "", &[]);
        let warned = CheckSection::new("b", "", &[issue(Severity::Warning, "x", "y")]);
        let failed = CheckSection::failed("c", "", "dosya yok".to_string());
        assert_eq!(CheckSummary { sections: vec![healthy.clone()] }.status(), HealthStatus::Healthy);
        assert_eq!(CheckSummary { sections: vec![healthy.clone(), warned.clone()] }.status(), HealthStatus::NeedsAttention);
        let summary = CheckSummary { sections: vec![healthy, warned, failed] };
        assert_eq!(summary.status(), HealthStatus::Broken);
        assert_eq!((summary.errors(), summary.warnings(), summary.notes()), (1, 1, 0));
        assert_eq!(CheckSummary::default().status(), HealthStatus::Healthy);
    }
}
