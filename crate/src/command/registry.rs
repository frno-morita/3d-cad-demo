//! Command registry: names, aliases and prefix matching. Owned by task `1.0`.
//!
//! This is the *only* place prefix matching lives. Command names, option names
//! and any future dynamic candidate list all go through [`match_prefix`], so the
//! rule — exact match wins, then a unique prefix, otherwise ambiguous — is
//! stated once and changes once.
//!
//! Two rules are worth stating up front because they are the ones a user feels:
//!
//! - **An exact match always wins**, even when it is also a prefix of something
//!   longer. `Line` resolves to `Line` in a registry that also holds `Linetype`.
//!   Without this, adding a command would silently break an existing one.
//! - **Aliases match exactly only.** They exist to be short; prefix-matching them
//!   too would make one-letter aliases ambiguous with each other and make the
//!   result depend on which of the two rules fired first.
//!
//! Typability is delegated to [`super::parser`]: a name or alias is accepted only
//! if `parse` reads it back as a bare [`ParsedInput::Word`]. So the registry
//! cannot hold `5`, `r5`, `H=1` or `a b` — tokens that would be lexed as a
//! number, a relative point, an option or nothing at all, and could therefore
//! never reach [`Registry::resolve`] no matter what the user typed.

use super::parser::{self, ParsedInput};
use std::fmt;

/// Handle to a registered command.
///
/// Opaque on purpose: callers pass it back rather than doing their own lookups,
/// so the storage can change without touching them. Valid only for the
/// [`Registry`] that produced it — [`Registry::get`] returns `None` otherwise,
/// which is why it returns an `Option` rather than indexing.
///
/// A bare index is sound here because a `Registry` is **append-only**: commands
/// are registered at startup and never removed, so an id cannot come to point at
/// a different command. Removal would need the generational treatment
/// `kernel::topo::id` gives entities; if it is ever added, this comment is the
/// thing that has to change with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandId(usize);

/// One command's identity: what to call it and what options it takes.
///
/// Built by chaining, so adding a field later cannot break existing call sites:
///
/// ```
/// use aurora::command::registry::CommandSpec;
/// let spec = CommandSpec::new("Line").alias("l").option("Height");
/// assert_eq!(spec.name(), "Line");
/// ```
///
/// Deliberately data only — no execution closure. Dispatch belongs to `1.1`'s
/// session, and keeping this inert is what lets the registry be built, inspected
/// and tested without a `Document`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandSpec {
    name: String,
    aliases: Vec<String>,
    options: Vec<String>,
}

impl CommandSpec {
    /// Start a spec. The name is validated by [`Registry::insert`], not here, so
    /// that every rejection carries the same error type.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Add an exact-match alias.
    #[must_use]
    pub fn alias(mut self, alias: impl Into<String>) -> Self {
        self.aliases.push(alias.into());
        self
    }

    /// Add an option name. Declaration order is preserved and is meaningful: it
    /// is the order the prompt shows option chips in.
    #[must_use]
    pub fn option(mut self, option: impl Into<String>) -> Self {
        self.options.push(option.into());
        self
    }

    /// Canonical name, as registered.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Aliases, in declaration order.
    pub fn aliases(&self) -> &[String] {
        &self.aliases
    }

    /// Option names, in declaration order.
    pub fn options(&self) -> &[String] {
        &self.options
    }

    /// Every token that resolves to this command.
    fn tokens(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.name.as_str()).chain(self.aliases.iter().map(String::as_str))
    }
}

/// Why a command could not be registered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    /// The token cannot be typed at the command line, so it could never be
    /// resolved. See the module docs.
    NotTypable {
        /// The offending name or alias.
        token: String,
    },
    /// The token already resolves to another command. Case-insensitive, since
    /// resolution is.
    Duplicate {
        /// The offending name or alias.
        token: String,
        /// The command that already owns it.
        existing: String,
    },
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotTypable { token } => {
                write!(f, "`{token}` cannot be typed as a command name")
            }
            Self::Duplicate { token, existing } => {
                write!(f, "`{token}` already resolves to `{existing}`")
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// Result of matching a typed token against a list of candidates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Match {
    /// Exactly one candidate. Its index in the list given.
    Unique(usize),
    /// Several candidates share the prefix. Indices, ascending.
    Ambiguous(Vec<usize>),
    /// Nothing matched.
    Unknown,
}

/// Result of resolving a typed token against a [`Registry`].
///
/// [`Resolution::Ambiguous`] carries ids rather than names so that the
/// autocomplete list can later show a description, an icon or a
/// most-recently-used ordering without this signature changing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// One command. An exact name, an exact alias, or a unique prefix.
    Unique(CommandId),
    /// Several commands share the prefix, ordered by canonical name.
    Ambiguous(Vec<CommandId>),
    /// Nothing matched.
    Unknown,
}

/// Every registered command.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    commands: Vec<CommandSpec>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a command.
    ///
    /// Every token is validated *before* anything is stored, so a rejected
    /// insert leaves the registry exactly as it was. Rejecting rather than
    /// overwriting a duplicate is the point: a silently shadowed command is a
    /// bug that surfaces as "the menu item does nothing".
    pub fn insert(&mut self, spec: CommandSpec) -> Result<CommandId, RegistryError> {
        for token in spec.tokens() {
            if !is_typable(token) {
                return Err(RegistryError::NotTypable {
                    token: token.to_string(),
                });
            }
            if let Some(existing) = self.owner_of(token) {
                return Err(RegistryError::Duplicate {
                    token: token.to_string(),
                    existing: existing.to_string(),
                });
            }
        }
        // A spec whose own alias repeats its name would resolve fine, but it
        // means the caller has a mistake in it, so say so.
        let mut seen: Vec<&str> = Vec::new();
        for token in spec.tokens() {
            if let Some(clash) = seen
                .iter()
                .find(|other| other.eq_ignore_ascii_case(token))
                .copied()
            {
                return Err(RegistryError::Duplicate {
                    token: token.to_string(),
                    existing: clash.to_string(),
                });
            }
            seen.push(token);
        }

        self.commands.push(spec);
        Ok(CommandId(self.commands.len() - 1))
    }

    /// The spec behind an id, or `None` if the id came from another registry.
    pub fn get(&self, id: CommandId) -> Option<&CommandSpec> {
        self.commands.get(id.0)
    }

    /// How many commands are registered.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// Whether nothing is registered.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Every command with its id, in registration order.
    pub fn iter(&self) -> impl Iterator<Item = (CommandId, &CommandSpec)> {
        self.commands
            .iter()
            .enumerate()
            .map(|(index, spec)| (CommandId(index), spec))
    }

    /// Resolve a typed token to a command.
    ///
    /// Order: exact name, then exact alias, then prefix over names. An
    /// [`Resolution::Ambiguous`] list is sorted by canonical name, so what the
    /// user sees does not depend on the order commands happened to be
    /// registered in — registration order is an implementation detail and must
    /// not leak into the UI.
    pub fn resolve(&self, token: &str) -> Resolution {
        if token.is_empty() {
            return Resolution::Unknown;
        }
        if let Some(index) = self
            .commands
            .iter()
            .position(|spec| spec.name.eq_ignore_ascii_case(token))
        {
            return Resolution::Unique(CommandId(index));
        }
        if let Some(index) = self.commands.iter().position(|spec| {
            spec.aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(token))
        }) {
            return Resolution::Unique(CommandId(index));
        }

        let names: Vec<&str> = self.commands.iter().map(CommandSpec::name).collect();
        match match_prefix(token, &names) {
            Match::Unique(index) => Resolution::Unique(CommandId(index)),
            Match::Unknown => Resolution::Unknown,
            Match::Ambiguous(mut indices) => {
                indices.sort_by_key(|&index| self.commands[index].name.to_ascii_lowercase());
                Resolution::Ambiguous(indices.into_iter().map(CommandId).collect())
            }
        }
    }

    /// Resolve a possibly-abbreviated option key against one command's options,
    /// using the same rules as command resolution. Indices are into
    /// [`CommandSpec::options`].
    ///
    /// Ambiguity keeps declaration order here, unlike [`Registry::resolve`]:
    /// for options that order is the command's own choice and is what the prompt
    /// displays.
    pub fn resolve_option(&self, id: CommandId, key: &str) -> Match {
        match self.get(id) {
            Some(spec) => match_prefix(key, spec.options()),
            None => Match::Unknown,
        }
    }

    /// Which command already answers to `token`, if any.
    fn owner_of(&self, token: &str) -> Option<&str> {
        self.commands
            .iter()
            .find(|spec| {
                spec.tokens()
                    .any(|existing| existing.eq_ignore_ascii_case(token))
            })
            .map(CommandSpec::name)
    }
}

/// Whether a token can be typed and read back as a bare word.
///
/// Goes through the parser rather than re-implementing the character rules, so
/// the registry can never accept a name the lexer would read as something else.
fn is_typable(token: &str) -> bool {
    parser::parse(token) == Ok(ParsedInput::Word(token.to_string()))
}

/// Match `token` against `candidates`: exact match wins, then a unique prefix,
/// otherwise every candidate sharing the prefix, ascending by index.
///
/// Case-insensitive over ASCII, which is all a candidate may contain — see
/// [`super::parser::is_command_word`]. Public because Phase 3 tools prompt with
/// option sets built at runtime, and they must match the way everything else
/// does rather than growing their own comparison.
pub fn match_prefix<S: AsRef<str>>(token: &str, candidates: &[S]) -> Match {
    if token.is_empty() {
        return Match::Unknown;
    }
    if let Some(index) = candidates
        .iter()
        .position(|candidate| candidate.as_ref().eq_ignore_ascii_case(token))
    {
        return Match::Unique(index);
    }
    let hits: Vec<usize> = candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| starts_with_ignore_ascii_case(candidate.as_ref(), token))
        .map(|(index, _)| index)
        .collect();
    match hits.len() {
        0 => Match::Unknown,
        1 => Match::Unique(hits[0]),
        _ => Match::Ambiguous(hits),
    }
}

/// ASCII-case-insensitive `starts_with`.
///
/// Compares bytes rather than slicing into a `&str`, so a `prefix` length that
/// falls inside a multi-byte character is a mismatch instead of a panic.
fn starts_with_ignore_ascii_case(haystack: &str, prefix: &str) -> bool {
    haystack.len() >= prefix.len()
        && haystack.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A registry shaped like the real one will be, including the traps: `Line`
    /// is a strict prefix of `Linetype`, and `L`/`Lo` collide on prefix.
    fn registry() -> Registry {
        let mut registry = Registry::new();
        for spec in [
            CommandSpec::new("Line")
                .alias("l")
                .option("Height")
                .option("Horizontal")
                .option("Close"),
            CommandSpec::new("Linetype"),
            CommandSpec::new("Loft"),
            CommandSpec::new("Circle").alias("c").option("Diameter"),
            CommandSpec::new("Rectangle").alias("rec"),
        ] {
            registry.insert(spec).expect("fixture must be valid");
        }
        registry
    }

    fn name(registry: &Registry, id: CommandId) -> &str {
        registry.get(id).expect("id from this registry").name()
    }

    fn names(registry: &Registry, resolution: &Resolution) -> Vec<String> {
        match resolution {
            Resolution::Ambiguous(ids) => ids
                .iter()
                .map(|&id| name(registry, id).to_string())
                .collect(),
            other => panic!("expected an ambiguous resolution, got {other:?}"),
        }
    }

    fn resolved(registry: &Registry, token: &str) -> String {
        match registry.resolve(token) {
            Resolution::Unique(id) => name(registry, id).to_string(),
            other => panic!("`{token}` should resolve uniquely, got {other:?}"),
        }
    }

    // -- resolution rules --------------------------------------------------

    /// The rule that stops adding a command from breaking an existing one:
    /// `Line` must keep resolving after `Linetype` is registered.
    #[test]
    fn an_exact_name_beats_an_ambiguous_prefix() {
        let registry = registry();
        assert_eq!(resolved(&registry, "Line"), "Line");
        // Proof the trap is live: one character less really is ambiguous.
        assert!(matches!(
            registry.resolve("Lin"),
            Resolution::Ambiguous(ref ids) if ids.len() == 2
        ));
    }

    #[test]
    fn a_unique_prefix_resolves() {
        let registry = registry();
        assert_eq!(resolved(&registry, "Ci"), "Circle");
        assert_eq!(resolved(&registry, "Linet"), "Linetype");
        assert_eq!(resolved(&registry, "Lof"), "Loft");
    }

    #[test]
    fn an_ambiguous_prefix_lists_every_candidate() {
        let registry = registry();
        assert_eq!(
            names(&registry, &registry.resolve("Li")),
            ["Line", "Linetype"]
        );
    }

    /// The interaction between the two rules, which is not obvious: `L` is a
    /// prefix of three commands *and* an exact alias of `Line`. The alias wins,
    /// because exact beats prefix — so aliasing a letter deliberately removes an
    /// ambiguity rather than adding to it. This is Rhino's behaviour, and it is
    /// the reason aliases are checked before prefixes rather than merged in.
    #[test]
    fn an_exact_alias_wins_over_an_otherwise_ambiguous_prefix() {
        let registry = registry();
        let prefix_hits: Vec<&str> = registry
            .iter()
            .map(|(_, spec)| spec.name())
            .filter(|name| name.to_ascii_lowercase().starts_with('l'))
            .collect();
        assert_eq!(
            prefix_hits,
            ["Line", "Linetype", "Loft"],
            "the trap is live"
        );
        assert_eq!(resolved(&registry, "L"), "Line");
    }

    /// Determinism, and the reason `resolve` sorts: the list is rendered in the
    /// autocomplete dropdown, and it must not depend on registration order.
    #[test]
    fn ambiguity_order_does_not_depend_on_registration_order() {
        let mut reversed = Registry::new();
        for spec in [
            CommandSpec::new("Loft"),
            CommandSpec::new("Linetype"),
            CommandSpec::new("Line"),
        ] {
            reversed.insert(spec).expect("valid");
        }
        assert_eq!(
            names(&reversed, &reversed.resolve("L")),
            ["Line", "Linetype", "Loft"]
        );
    }

    #[test]
    fn resolution_ignores_case_everywhere() {
        let registry = registry();
        for token in ["line", "LINE", "LiNe"] {
            assert_eq!(resolved(&registry, token), "Line", "`{token}`");
        }
        for token in ["l", "L"] {
            // `l` is an exact alias of Line *and* a prefix of three commands.
            assert_eq!(
                registry.resolve(token),
                registry.resolve(&token.to_uppercase())
            );
        }
        assert_eq!(resolved(&registry, "REC"), "Rectangle");
    }

    /// An exact alias resolves; a *prefix* of an alias does not. Otherwise every
    /// one-letter alias would collide with every other, and the answer would
    /// depend on which rule fired first.
    #[test]
    fn aliases_match_exactly_and_are_never_prefix_matched() {
        let registry = registry();
        assert_eq!(resolved(&registry, "rec"), "Rectangle");
        assert_eq!(resolved(&registry, "c"), "Circle");
        // `re` is not an alias prefix -- it resolves as a name prefix instead.
        assert_eq!(resolved(&registry, "re"), "Rectangle");
        // `l` is Line's alias, so it wins over the three names starting with L.
        assert_eq!(resolved(&registry, "l"), "Line");
    }

    #[test]
    fn an_unknown_or_empty_token_resolves_to_nothing() {
        let registry = registry();
        for token in ["", "zz", "Quux", "Lineage"] {
            assert_eq!(registry.resolve(token), Resolution::Unknown, "`{token}`");
        }
        assert_eq!(Registry::new().resolve("Line"), Resolution::Unknown);
    }

    // -- registration ------------------------------------------------------

    #[test]
    fn a_duplicate_name_or_alias_is_rejected_not_shadowed() {
        let mut registry = registry();
        let cases = [
            CommandSpec::new("Line"),
            CommandSpec::new("LINE"),
            CommandSpec::new("Fillet").alias("l"),
            CommandSpec::new("l"),
            CommandSpec::new("Fillet").alias("Circle"),
        ];
        for spec in cases {
            let outcome = registry.insert(spec.clone());
            assert!(
                matches!(outcome, Err(RegistryError::Duplicate { .. })),
                "{spec:?} -> {outcome:?}"
            );
        }
    }

    #[test]
    fn a_spec_may_not_repeat_its_own_name_as_an_alias() {
        let mut registry = Registry::new();
        let outcome = registry.insert(CommandSpec::new("Line").alias("LINE"));
        assert!(matches!(outcome, Err(RegistryError::Duplicate { .. })));
    }

    /// Validation happens before anything is stored, so a rejected insert is a
    /// no-op rather than half-applied.
    #[test]
    fn a_rejected_insert_leaves_the_registry_unchanged() {
        let mut registry = registry();
        let before = registry.len();
        // Valid name, second alias already taken: the failure is found after the
        // name has been checked, which is exactly when a partial write would
        // have happened.
        let outcome = registry.insert(CommandSpec::new("Fillet").alias("f").alias("c"));
        assert!(matches!(outcome, Err(RegistryError::Duplicate { .. })));
        assert_eq!(registry.len(), before);
        assert_eq!(registry.resolve("Fillet"), Resolution::Unknown);
        assert_eq!(registry.resolve("f"), Resolution::Unknown);
        assert_eq!(resolved(&registry, "c"), "Circle");
    }

    /// The parser/registry contract: a name that cannot be typed cannot be
    /// registered. Without this, `r5` could be registered and never reachable,
    /// because the lexer reads it as a relative distance.
    #[test]
    fn a_name_that_cannot_be_typed_cannot_be_registered() {
        let mut registry = Registry::new();
        for token in [
            "",
            " ",
            "5",
            "r5",
            "w5",
            "1,2",
            "H=1",
            "a b",
            "@x",
            "<45",
            "-x",
            ".x",
            "Ünïcode",
            "a\"b",
        ] {
            let outcome = registry.insert(CommandSpec::new(token));
            assert!(
                matches!(outcome, Err(RegistryError::NotTypable { .. })),
                "`{token}` -> {outcome:?}"
            );
            let outcome = registry.insert(CommandSpec::new("Fillet").alias(token));
            assert!(
                matches!(outcome, Err(RegistryError::NotTypable { .. })),
                "alias `{token}` -> {outcome:?}"
            );
        }
        assert!(registry.is_empty());
    }

    /// The other half of the contract, as a property over the whole registry:
    /// every token in it must round-trip through the parser as a word.
    #[test]
    fn every_registered_token_round_trips_through_the_parser() {
        let registry = registry();
        for (id, spec) in registry.iter() {
            for token in spec.tokens() {
                assert_eq!(
                    parser::parse(token),
                    Ok(ParsedInput::Word(token.to_string())),
                    "`{token}`"
                );
                // And it actually resolves back to the command that owns it.
                assert_eq!(registry.resolve(token), Resolution::Unique(id), "`{token}`");
            }
        }
    }

    #[test]
    fn an_id_from_another_registry_yields_nothing() {
        let registry = registry();
        let (id, _) = registry.iter().next().expect("non-empty");
        assert!(Registry::new().get(id).is_none());
        assert_eq!(Registry::new().resolve_option(id, "Height"), Match::Unknown);
    }

    // -- options -----------------------------------------------------------

    #[test]
    fn an_option_key_may_be_abbreviated() {
        let registry = registry();
        let Resolution::Unique(line) = registry.resolve("Line") else {
            panic!("Line must resolve");
        };
        let options = registry.get(line).expect("valid id").options();
        // `Height` and `Horizontal` share H, so H is ambiguous and He is not.
        assert_eq!(registry.resolve_option(line, "He"), Match::Unique(0));
        assert_eq!(registry.resolve_option(line, "c"), Match::Unique(2));
        assert_eq!(
            registry.resolve_option(line, "H"),
            Match::Ambiguous(vec![0, 1])
        );
        assert_eq!(registry.resolve_option(line, "zz"), Match::Unknown);
        assert_eq!(options[0], "Height");
    }

    #[test]
    fn option_matching_follows_the_same_rules_as_command_matching() {
        // Exact wins over a longer prefix match, and case is ignored -- the same
        // two rules, because it is the same matcher.
        let candidates = ["Height", "HeightMode"];
        assert_eq!(match_prefix("Height", &candidates), Match::Unique(0));
        assert_eq!(match_prefix("HEIGHT", &candidates), Match::Unique(0));
        assert_eq!(match_prefix("Heightm", &candidates), Match::Unique(1));
        assert_eq!(match_prefix("H", &candidates), Match::Ambiguous(vec![0, 1]));
    }

    /// Declaration order is the command's own choice and is what the prompt
    /// renders, so option ambiguity preserves it rather than sorting.
    #[test]
    fn option_ambiguity_preserves_declaration_order() {
        let candidates = ["Zebra", "Zulu", "Zone"];
        assert_eq!(
            match_prefix("Z", &candidates),
            Match::Ambiguous(vec![0, 1, 2])
        );
    }

    #[test]
    fn matching_an_empty_token_or_an_empty_list_finds_nothing() {
        let candidates = ["Height"];
        assert_eq!(match_prefix("", &candidates), Match::Unknown);
        let empty: [&str; 0] = [];
        assert_eq!(match_prefix("Height", &empty), Match::Unknown);
    }

    /// A registry can never hold a non-ASCII name — the parser rejects them — but
    /// [`match_prefix`] is public and takes any candidate list, so it must be
    /// total. The hazard is that a prefix length can fall inside a multi-byte
    /// character; byte comparison makes that a mismatch instead of a panic.
    #[test]
    fn a_multibyte_token_cannot_panic_the_matcher() {
        let candidates = ["Height", "Ünïcode"];
        // `Ü` is two bytes, and genuinely is a prefix of the second candidate.
        assert_eq!(match_prefix("Ü", &candidates), Match::Unique(1));
        // `é` shares its first byte with `Ü` and differs in the second, so the
        // comparison lands mid-character and must simply fail.
        assert_eq!(match_prefix("é", &candidates), Match::Unknown);
        // And a prefix longer than every candidate cannot slice past the end.
        assert_eq!(match_prefix("Ünïcodes", &candidates), Match::Unknown);
    }

    #[test]
    fn every_error_says_something() {
        let errors = [
            RegistryError::NotTypable {
                token: "r5".to_string(),
            },
            RegistryError::Duplicate {
                token: "l".to_string(),
                existing: "Line".to_string(),
            },
        ];
        for error in errors {
            let message = error.to_string();
            assert!(!message.is_empty(), "{error:?} has no message");
            assert!(!message.contains("{"), "{error:?}: {message}");
        }
    }
}
