//! A loot profile's patterns. A profile repeats a few of them over many rules, so each different
//! one is kept once and compiled when it is first needed.
//!
//! VTClassic reads .NET patterns. What `regex` takes is run by it; a pattern with look-ahead,
//! look-behind or a back-reference goes to `fancy-regex`, with a limit on its work; anything
//! neither takes is matched as plain text, as VTClassic matches a pattern that is not valid.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use regex::Regex;

/// The most steps back a pattern with look-around may take over one string. A sound pattern over
/// an item's name takes a few hundred.
const BACKTRACK_LIMIT: usize = 100_000;

#[derive(Debug)]
enum Compiled {
    Plain(Regex),
    Fancy(Box<fancy_regex::Regex>),
    /// Not a pattern either library reads: the text itself.
    Text(Regex),
}

/// One pattern of a profile.
#[derive(Debug)]
pub(super) struct Pattern {
    written: String,
    compiled: OnceLock<Compiled>,
    /// It once ran past the limit, so it is not run again.
    gave_up: AtomicBool,
}

impl Pattern {
    fn new(written: &str) -> Self {
        Self {
            written: written.to_owned(),
            compiled: OnceLock::new(),
            gave_up: AtomicBool::new(false),
        }
    }

    /// The pattern as the profile writes it.
    pub(super) fn as_str(&self) -> &str {
        &self.written
    }

    fn compiled(&self) -> &Compiled {
        self.compiled.get_or_init(|| {
            let translated = crate::pattern::translate(&self.written);
            if let Ok(rx) = Regex::new(&translated) {
                return Compiled::Plain(rx);
            }
            fancy_regex::RegexBuilder::new(&translated)
                .backtrack_limit(BACKTRACK_LIMIT)
                .build()
                .map_or_else(
                    |_| {
                        let literal = Regex::new(&regex::escape(&self.written))
                            .unwrap_or_else(|e| unreachable!("an escaped pattern: {e}"));
                        Compiled::Text(literal)
                    },
                    |rx| Compiled::Fancy(Box::new(rx)),
                )
        })
    }

    /// Compile it now. Answers whether that had not been done.
    pub(super) fn prepare(&self) -> bool {
        let fresh = self.compiled.get().is_none();
        self.compiled();
        fresh
    }

    pub(super) fn is_compiled(&self) -> bool {
        self.compiled.get().is_some()
    }

    /// Whether `text` matches; `None` when the pattern needs more work than is allowed.
    pub(super) fn is_match(&self, text: &str) -> Option<bool> {
        match self.compiled() {
            Compiled::Plain(rx) | Compiled::Text(rx) => Some(rx.is_match(text)),
            Compiled::Fancy(rx) => {
                if self.gave_up.load(Ordering::Relaxed) {
                    return None;
                }
                let found = rx.is_match(text).ok();
                if found.is_none() {
                    self.gave_up.store(true, Ordering::Relaxed);
                }
                found
            }
        }
    }

    /// Why it does not work as written, as far as is known yet.
    pub(super) fn problem(&self) -> Option<&'static str> {
        if matches!(self.compiled.get(), Some(Compiled::Text(_))) {
            Some("is not a pattern this client reads, so it is matched as plain text")
        } else if self.gave_up.load(Ordering::Relaxed) {
            Some("takes too long to match, so it is no longer tried")
        } else {
            None
        }
    }
}

/// The patterns met while a profile is read, each once.
#[derive(Debug, Default)]
pub(super) struct Patterns(HashMap<String, Arc<Pattern>>);

impl Patterns {
    pub(super) fn get(&mut self, written: &str) -> Arc<Pattern> {
        if let Some(p) = self.0.get(written) {
            return Arc::clone(p);
        }
        let p = Arc::new(Pattern::new(written));
        self.0.insert(written.to_owned(), Arc::clone(&p));
        p
    }
}
