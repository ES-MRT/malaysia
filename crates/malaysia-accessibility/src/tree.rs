use std::fmt::Write;

use crate::atspi::{Atspi, EDITABLE, Element, Reference, SENSITIVE, SHOWING};

const MOST_VISITED: usize = 4000;
const DEEPEST: usize = 48;
const LONGEST_NAME: usize = 120;
const STATES: [(u64, &str); 6] = [
    (1 << 4, "checked"),
    (EDITABLE, "editable"),
    (1 << 10, "expanded"),
    (1 << 12, "focused"),
    (1 << 20, "pressed"),
    (1 << 23, "selected"),
];

pub struct Walk<'a> {
    atspi: &'a Atspi,
    origin: Option<(i32, i32)>,
    keep: &'a dyn Fn(&Element) -> bool,
    nested: bool,
    limit: usize,
    pub kept: usize,
    pub truncated: bool,
    pub lines: String,
    visited: usize,
}

impl<'a> Walk<'a> {
    pub fn new(
        atspi: &'a Atspi,
        origin: Option<(i32, i32)>,
        keep: &'a dyn Fn(&Element) -> bool,
        nested: bool,
        limit: usize,
    ) -> Walk<'a> {
        Walk {
            atspi,
            origin,
            keep,
            nested,
            limit,
            kept: 0,
            truncated: false,
            lines: String::new(),
            visited: 0,
        }
    }

    pub fn from(&mut self, at: &Reference, depth: usize, above: &str) {
        if self.kept >= self.limit || self.visited >= MOST_VISITED || depth > DEEPEST {
            self.truncated = true;
            return;
        }
        self.visited += 1;
        let Ok(element) = self.atspi.describe(at) else {
            return;
        };
        if element.states & SHOWING == 0 && self.visited > 1 {
            return;
        }
        let name = element.name.trim();
        let echoes_parent = self.nested && element.actions.is_empty() && name == above;
        let kept = (self.keep)(&element) && !echoes_parent;
        if kept {
            self.kept += 1;
            let indent = if self.nested { depth } else { 0 };
            let _ = writeln!(
                self.lines,
                "{:indent$}{}",
                "",
                line(&element, self.origin),
                indent = 2 * indent
            );
        }
        let above = if kept { name } else { above };
        for child in self.atspi.children(at).unwrap_or_default() {
            self.from(&child, depth + usize::from(kept && self.nested), above);
        }
    }
}

pub fn worth_showing(element: &Element) -> bool {
    !element.name.trim().is_empty() || !element.actions.is_empty() || element.states & EDITABLE != 0
}

pub fn line(element: &Element, origin: Option<(i32, i32)>) -> String {
    let mut line = element.role.to_string();
    let name = element.name.trim();
    if !name.is_empty() {
        let shown: String = name.chars().take(LONGEST_NAME).collect();
        let cut = if shown.len() < name.len() { "…" } else { "" };
        let _ = write!(line, " \"{shown}{cut}\"");
    }
    let mut states: Vec<&str> = STATES
        .iter()
        .filter(|(state, _)| element.states & state != 0)
        .map(|(_, name)| *name)
        .collect();
    if !element.actions.is_empty() && element.states & SENSITIVE == 0 {
        states.push("disabled");
    }
    if !states.is_empty() {
        let _ = write!(line, " [{}]", states.join(", "));
    }
    if !element.actions.is_empty() {
        let _ = write!(line, " actions: {}", element.actions.join(", "));
    }
    if let (Some((x, y, width, height)), Some((left, top))) = (element.placed(), origin) {
        let _ = write!(line, " at {},{} {width}x{height}", left + x, top + y);
    }
    let _ = write!(line, " id={}", element.at.id());
    line
}
