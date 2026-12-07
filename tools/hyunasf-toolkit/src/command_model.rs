//! The command tree and argument descriptions the interface is built from, read from the clap definitions of the
//! command line program at run time (no command is named in this crate).
//!
//! [`CommandTree::from_command_line`] walks a `clap::Command`: every sub command becomes a [`CommandNode`], every
//! argument an [`ArgumentModel`] (positional / option / flag, choices, defaults, help). Global arguments of a parent are
//! handed down to its sub commands, exactly as clap does when it parses. This module is pure: no window code.

use clap::builder::ValueParser;
use clap::{Arg, ArgAction, Command, value_parser};

/// How an argument is written on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgumentKind {
    /// A bare value (`item`).
    Positional,
    /// A named value (`--limit 5`).
    Option,
    /// A switch without a value (`--all`).
    Flag,
}

/// One accepted value of an argument that only takes a fixed set of values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub name: String,
    pub help: String,
}

/// One argument of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgumentModel {
    /// The clap identifier; form values are stored under it.
    pub identifier: String,
    pub kind: ArgumentKind,
    pub long: Option<String>,
    pub short: Option<char>,
    /// The placeholder clap shows in the usage line (`SAYI`); empty for flags.
    pub value_name: String,
    pub help: String,
    pub required: bool,
    /// The argument may be given more than once.
    pub repeatable: bool,
    pub default_values: Vec<String>,
    /// Empty when any value is accepted.
    pub choices: Vec<Choice>,
    /// The value is parsed as an integer.
    pub numeric: bool,
    /// The value is a secret: it is masked on screen and never remembered.
    pub sensitive: bool,
}

impl ArgumentModel {
    /// The spelling used on the command line: `--limit`, `-o`, or the placeholder of a positional.
    pub fn spelling(&self) -> String {
        match (&self.long, self.short, self.kind) {
            (Some(long), _, _) => format!("--{long}"),
            (None, Some(short), _) => format!("-{short}"),
            (None, None, _) if self.value_name.is_empty() => self.identifier.clone(),
            (None, None, _) => self.value_name.clone(),
        }
    }

    /// Short text for the form label: the spelling plus the placeholder of an option (`--limit <SAYI>`).
    pub fn label(&self) -> String {
        match self.kind {
            ArgumentKind::Option if !self.value_name.is_empty() => format!("{} <{}>", self.spelling(), self.value_name),
            _ => self.spelling(),
        }
    }

    fn from_clap(argument: &Arg) -> Option<Self> {
        if argument.is_hide_set() {
            return None;
        }
        let (kind, repeatable) = match argument.get_action() {
            ArgAction::Set => (None, false),
            ArgAction::Append => (None, true),
            ArgAction::SetTrue | ArgAction::SetFalse | ArgAction::Count => (Some(ArgumentKind::Flag), false),
            // Help and version switches (and whatever clap adds later) are not something to fill in.
            _ => return None,
        };
        let kind = kind.unwrap_or(if argument.is_positional() { ArgumentKind::Positional } else { ArgumentKind::Option });
        let takes_many_values = argument.get_num_args().is_some_and(|range| range.max_values() > 1);
        let identifier = argument.get_id().as_str().to_string();
        let value_name = match kind {
            ArgumentKind::Flag => String::new(),
            _ => argument.get_value_names().and_then(|names| names.first()).map(|name| name.to_string()).unwrap_or_else(|| identifier.to_uppercase()),
        };
        let choices = match kind {
            ArgumentKind::Flag => Vec::new(),
            _ => argument
                .get_possible_values()
                .into_iter()
                .filter(|value| !value.is_hide_set())
                .map(|value| Choice { name: value.get_name().to_string(), help: value.get_help().map(ToString::to_string).unwrap_or_default() })
                .collect(),
        };
        Some(Self {
            sensitive: is_sensitive_name(&identifier),
            identifier,
            kind,
            long: argument.get_long().map(str::to_string),
            short: argument.get_short(),
            value_name,
            help: argument.get_help().map(ToString::to_string).unwrap_or_default(),
            required: argument.is_required_set(),
            repeatable: kind != ArgumentKind::Flag && (repeatable || takes_many_values),
            default_values: argument.get_default_values().iter().map(|value| value.to_string_lossy().into_owned()).collect(),
            choices,
            numeric: is_integer_parser(argument.get_value_parser()),
        })
    }
}

/// Whether an argument name says its value is a secret (a password must never be shown or stored).
fn is_sensitive_name(identifier: &str) -> bool {
    let lowercase = identifier.to_lowercase();
    ["password", "passwd", "parola", "sifre", "şifre", "secret", "token"].iter().any(|marker| lowercase.contains(marker))
}

/// Whether `parser` is one of clap's integer parsers.
fn is_integer_parser(parser: &ValueParser) -> bool {
    let integer_parsers: [ValueParser; 10] = [
        value_parser!(u8).into(),
        value_parser!(u16).into(),
        value_parser!(u32).into(),
        value_parser!(u64).into(),
        value_parser!(usize).into(),
        value_parser!(i8).into(),
        value_parser!(i16).into(),
        value_parser!(i32).into(),
        value_parser!(i64).into(),
        value_parser!(isize).into(),
    ];
    integer_parsers.iter().any(|candidate| candidate.type_id() == parser.type_id())
}

/// One command: a group of sub commands, something that runs, or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandNode {
    /// Names from the first level down to this command (`["proto", "list"]`).
    pub path: Vec<String>,
    pub about: String,
    pub after_help: String,
    /// Own arguments plus the global arguments of the parents, in definition order.
    pub arguments: Vec<ArgumentModel>,
    pub children: Vec<CommandNode>,
    /// False for a pure group (clap requires one of its sub commands).
    pub runnable: bool,
}

impl CommandNode {
    pub fn name(&self) -> &str {
        self.path.last().map(String::as_str).unwrap_or_default()
    }

    /// The path as typed on the command line (`proto list`).
    pub fn display_path(&self) -> String {
        self.path.join(" ")
    }

    pub fn argument(&self, identifier: &str) -> Option<&ArgumentModel> {
        self.arguments.iter().find(|argument| argument.identifier == identifier)
    }

    pub fn positionals(&self) -> impl Iterator<Item = &ArgumentModel> {
        self.arguments.iter().filter(|argument| argument.kind == ArgumentKind::Positional)
    }

    fn from_clap(command: &Command, parent_path: &[String], inherited: &[ArgumentModel], hidden_arguments: &[&str]) -> Self {
        let mut path = parent_path.to_vec();
        path.push(command.get_name().to_string());

        let own: Vec<(ArgumentModel, bool)> = command
            .get_arguments()
            .filter(|argument| !hidden_arguments.contains(&argument.get_id().as_str()))
            .filter_map(|argument| Some((ArgumentModel::from_clap(argument)?, argument.is_global_set())))
            .collect();
        let handed_down: Vec<ArgumentModel> =
            inherited.iter().cloned().chain(own.iter().filter(|(_, global)| *global).map(|(argument, _)| argument.clone())).collect();
        // Own arguments first, then what the parents hand down (the more specific ones on top of the form).
        let arguments = own.into_iter().map(|(argument, _)| argument).chain(inherited.iter().cloned()).collect();

        let children: Vec<CommandNode> = visible_sub_commands(command).map(|child| Self::from_clap(child, &path, &handed_down, hidden_arguments)).collect();
        Self {
            path,
            about: command.get_about().map(ToString::to_string).unwrap_or_default(),
            after_help: command.get_after_help().map(ToString::to_string).unwrap_or_default(),
            arguments,
            runnable: children.is_empty() || !command.is_subcommand_required_set(),
            children,
        }
    }
}

/// Sub commands worth showing: not hidden, and not clap's generated `help`.
fn visible_sub_commands(command: &Command) -> impl Iterator<Item = &Command> {
    command.get_subcommands().filter(|child| !child.is_hide_set() && child.get_name() != "help")
}

/// Every command of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandTree {
    /// Name of the command line program (`hyunasf-tools`).
    pub program: String,
    pub about: String,
    pub version: String,
    pub commands: Vec<CommandNode>,
}

impl CommandTree {
    /// Reads the tree from the full command line definition. Arguments named in `hidden_arguments` are left out
    /// everywhere (the interface sets the output format and the repository itself).
    pub fn from_command_line(command_line: &Command, hidden_arguments: &[&str]) -> Self {
        let global: Vec<ArgumentModel> = command_line
            .get_arguments()
            .filter(|argument| argument.is_global_set() && !hidden_arguments.contains(&argument.get_id().as_str()))
            .filter_map(ArgumentModel::from_clap)
            .collect();
        Self {
            program: command_line.get_name().to_string(),
            about: command_line.get_about().map(ToString::to_string).unwrap_or_default(),
            version: command_line.get_version().unwrap_or_default().to_string(),
            commands: visible_sub_commands(command_line).map(|command| CommandNode::from_clap(command, &[], &global, hidden_arguments)).collect(),
        }
    }

    /// The command at `path`.
    pub fn find(&self, path: &[String]) -> Option<&CommandNode> {
        let (first, rest) = path.split_first()?;
        let mut node = self.commands.iter().find(|command| command.name() == first)?;
        for name in rest {
            node = node.children.iter().find(|child| child.name() == name)?;
        }
        Some(node)
    }

    /// The first command that can run, in display order (the start page).
    pub fn first_runnable(&self) -> Option<&CommandNode> {
        fn search(nodes: &[CommandNode]) -> Option<&CommandNode> {
            nodes.iter().find_map(|node| if node.runnable { Some(node) } else { search(&node.children) })
        }
        search(&self.commands)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small command line with every argument shape the interface handles.
    pub(crate) fn sample_command_line() -> Command {
        Command::new("sample-tools")
            .about("Örnek araçlar")
            .version("1.2.3")
            .subcommand_required(true)
            .arg(Arg::new("format").long("format").global(true).value_parser(["text", "json"]))
            .arg(Arg::new("verbose").long("verbose").global(true).action(ArgAction::SetTrue).help("Ayrıntılı"))
            .subcommand(Command::new("version").about("Sürüm").after_help("Örnek:\n  sample-tools version"))
            .subcommand(
                Command::new("data")
                    .about("Veri araçları")
                    .subcommand_required(true)
                    .arg(Arg::new("data-dir").long("data-dir").global(true).value_name("KLASÖR").help("Veri klasörü"))
                    .subcommand(
                        Command::new("list")
                            .about("Listeler")
                            .arg(Arg::new("kind").value_name("TÜR").required(true).value_parser(["item", "mob"]).help("item veya mob"))
                            .arg(Arg::new("name").value_name("AD"))
                            .arg(Arg::new("limit").long("limit").short('n').value_name("SAYI").value_parser(value_parser!(usize)).default_value("50"))
                            .arg(Arg::new("category").long("category").action(ArgAction::Append).value_parser(["native", "library", "unknown"]))
                            .arg(Arg::new("tag").long("tag").action(ArgAction::Append))
                            .arg(Arg::new("all").long("all").action(ArgAction::SetTrue).help("Hepsi"))
                            .arg(Arg::new("database-password").long("database-password"))
                            .arg(Arg::new("internal").long("internal").hide(true)),
                    )
                    .subcommand(Command::new("show").about("Gösterir").arg(Arg::new("kind").required(true).value_parser(["item", "mob"])).arg(
                        Arg::new("vnum").value_name("VNUM").required(true).value_parser(value_parser!(u32)),
                    ))
                    .subcommand(Command::new("secret").hide(true)),
            )
    }

    pub(crate) fn sample_tree() -> CommandTree {
        CommandTree::from_command_line(&sample_command_line(), &["format"])
    }

    pub(crate) fn path(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn tree_lists_groups_and_sub_commands() {
        let tree = sample_tree();
        assert_eq!((tree.program.as_str(), tree.about.as_str(), tree.version.as_str()), ("sample-tools", "Örnek araçlar", "1.2.3"));
        let names: Vec<&str> = tree.commands.iter().map(CommandNode::name).collect();
        assert_eq!(names, ["version", "data"]);
        let data = tree.find(&path(&["data"])).unwrap();
        assert!(!data.runnable);
        let children: Vec<&str> = data.children.iter().map(CommandNode::name).collect();
        assert_eq!(children, ["list", "show"], "hidden sub commands are left out");
        let version = tree.find(&path(&["version"])).unwrap();
        assert!(version.runnable);
        assert_eq!(version.after_help, "Örnek:\n  sample-tools version");
        assert_eq!(tree.first_runnable().unwrap().display_path(), "version");
        assert!(tree.find(&path(&["data", "missing"])).is_none());
    }

    #[test]
    fn arguments_are_described() {
        let tree = sample_tree();
        let list = tree.find(&path(&["data", "list"])).unwrap();
        let identifiers: Vec<&str> = list.arguments.iter().map(|argument| argument.identifier.as_str()).collect();
        // Own arguments, then the globals of the parents; `format` and the hidden argument are left out.
        assert_eq!(identifiers, ["kind", "name", "limit", "category", "tag", "all", "database-password", "verbose", "data-dir"]);

        let kind = list.argument("kind").unwrap();
        assert_eq!((kind.kind, kind.required, kind.label().as_str()), (ArgumentKind::Positional, true, "TÜR"));
        assert_eq!(kind.choices.iter().map(|choice| choice.name.as_str()).collect::<Vec<_>>(), ["item", "mob"]);
        assert_eq!(kind.help, "item veya mob");

        let limit = list.argument("limit").unwrap();
        assert_eq!((limit.kind, limit.required, limit.numeric), (ArgumentKind::Option, false, true));
        assert_eq!(limit.default_values, ["50"]);
        assert_eq!(limit.label(), "--limit <SAYI>");
        assert_eq!(limit.short, Some('n'));

        let category = list.argument("category").unwrap();
        assert!(category.repeatable && category.choices.len() == 3);
        assert!(list.argument("tag").unwrap().repeatable);

        let all = list.argument("all").unwrap();
        assert_eq!((all.kind, all.label().as_str(), all.value_name.as_str()), (ArgumentKind::Flag, "--all", ""));
        assert_eq!(list.argument("verbose").unwrap().kind, ArgumentKind::Flag);
        assert_eq!(list.argument("data-dir").unwrap().label(), "--data-dir <KLASÖR>");
        assert!(!list.argument("name").unwrap().numeric);
        assert_eq!(list.positionals().count(), 2);
    }

    #[test]
    fn secret_arguments_are_marked() {
        let tree = sample_tree();
        let list = tree.find(&path(&["data", "list"])).unwrap();
        assert!(list.argument("database-password").unwrap().sensitive);
        assert!(!list.argument("limit").unwrap().sensitive);
    }

    #[test]
    fn global_arguments_do_not_leak_to_other_groups() {
        let tree = sample_tree();
        let version = tree.find(&path(&["version"])).unwrap();
        let identifiers: Vec<&str> = version.arguments.iter().map(|argument| argument.identifier.as_str()).collect();
        assert_eq!(identifiers, ["verbose"]);
    }
}
