//! Style files (`.css`): a small subset of CSS.
//!
//! ```text
//! $gold: #ffd76a;                              a variable; use it as a value with $gold
//! * { position: absolute; }                    every part
//! #inventory { right: 200; bottom: 37; width: 176; height: 565; }
//! window button.small:hover text { text-color: $gold; }
//! slot, .cell { width: 32; height: 32; }       several selectors, one block
//! ```
//!
//! A selector part is a kind (or `*`), `#id`, `.class` and `:state` in any combination; parts separated by blanks
//! mean "somewhere inside". Values are numbers (pixels at interface scale 1; a trailing `px` is allowed),
//! percentages, colors, quoted texts and bare words. There are no nested blocks, no `@` rules, no inheritance.

use std::collections::HashMap;

use crate::scanner::{Scanner, ThemeError};
use crate::style::{ElementState, KNOWN_PROPERTIES};
use crate::value::Value;

/// One step of a selector: what a part must be to match.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Compound {
    /// `None` for `*` and for parts that name no kind.
    pub kind: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    /// The states the part must be in.
    pub state: ElementState,
}

/// Outermost ancestor first; the last compound is the part the rule styles.
#[derive(Debug, Clone, PartialEq)]
pub struct Selector {
    pub compounds: Vec<Compound>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub property: String,
    pub values: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub selector: Selector,
    pub declarations: Vec<Declaration>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyleSheet {
    /// In file order; a block with several selectors is one rule per selector.
    rules: Vec<Rule>,
    /// The file's variables, for the files that build on it ([`Self::parse_on`]).
    variables: HashMap<String, Vec<Value>>,
}

/// Characters a selector part can begin with besides a letter.
const SELECTOR_MARKS: [char; 4] = ['*', '#', '.', ':'];

impl StyleSheet {
    pub fn parse(source: &str) -> Result<Self, ThemeError> {
        Self::parse_on(source, &Self::default())
    }

    /// Reads a style file that builds on `base` (a theme's shared file): the result has the rules of `base`
    /// followed by the file's own, so among equally specific rules the file's own win, and the file may use the
    /// variables of `base`.
    pub fn parse_on(source: &str, base: &Self) -> Result<Self, ThemeError> {
        let mut scanner = Scanner::new(source);
        let mut variables = base.variables.clone();
        let mut rules = base.rules.clone();
        loop {
            scanner.skip_blank();
            if scanner.is_at_end() {
                return Ok(Self { rules, variables });
            }
            if scanner.accept('$') {
                let name = scanner.name("değişken adı")?.to_owned();
                scanner.skip_blank();
                scanner.expect(':')?;
                let values = Self::parse_values(&mut scanner, &variables)?;
                scanner.expect(';')?;
                variables.insert(name, values);
                continue;
            }
            let selectors = Self::parse_selectors(&mut scanner)?;
            let declarations = Self::parse_declarations(&mut scanner, &variables)?;
            rules.extend(selectors.into_iter().map(|selector| Rule { selector, declarations: declarations.clone() }));
        }
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// The selectors before a block, up to and including its `{`.
    fn parse_selectors(scanner: &mut Scanner<'_>) -> Result<Vec<Selector>, ThemeError> {
        let mut selectors = Vec::new();
        let mut compounds = Vec::new();
        loop {
            scanner.skip_blank();
            match scanner.peek() {
                Some('{' | ',') if compounds.is_empty() => return Err(scanner.error("seçici bekleniyordu")),
                Some('{') => {
                    scanner.advance();
                    selectors.push(Selector { compounds });
                    return Ok(selectors);
                }
                Some(',') => {
                    scanner.advance();
                    selectors.push(Selector { compounds: std::mem::take(&mut compounds) });
                }
                Some(character) if character.is_alphabetic() || character == '_' || SELECTOR_MARKS.contains(&character) => compounds.push(Self::parse_compound(scanner)?),
                Some(character) => return Err(scanner.error(format!("seçicide beklenmeyen karakter: '{character}'"))),
                None => return Err(scanner.error("'{' bekleniyordu, dosya bitti")),
            }
        }
    }

    fn parse_compound(scanner: &mut Scanner<'_>) -> Result<Compound, ThemeError> {
        let mut compound = Compound::default();
        if !scanner.accept('*') && scanner.peek().is_some_and(|character| !SELECTOR_MARKS.contains(&character)) {
            compound.kind = Some(scanner.name("parça türü")?.to_owned());
        }
        loop {
            if scanner.accept('#') {
                compound.id = Some(scanner.name("kimlik")?.to_owned());
            } else if scanner.accept('.') {
                compound.classes.push(scanner.name("sınıf adı")?.to_owned());
            } else if scanner.accept(':') {
                let word = scanner.name("durum adı")?;
                let state = ElementState::from_selector_word(word).ok_or_else(|| scanner.error(format!("bilinmeyen durum: ':{word}' (hover, pressed, disabled, selected)")))?;
                compound.state = compound.state.union(state);
            } else {
                return Ok(compound);
            }
        }
    }

    /// The declarations of a block, up to and including its `}`.
    fn parse_declarations(scanner: &mut Scanner<'_>, variables: &HashMap<String, Vec<Value>>) -> Result<Vec<Declaration>, ThemeError> {
        let mut declarations = Vec::new();
        loop {
            scanner.skip_blank();
            if scanner.accept('}') {
                return Ok(declarations);
            }
            let property = scanner.name("özellik adı")?.to_owned();
            if !KNOWN_PROPERTIES.contains(&property.as_str()) {
                return Err(scanner.error(format!("bilinmeyen özellik: '{property}'")));
            }
            scanner.skip_blank();
            scanner.expect(':')?;
            let values = Self::parse_values(scanner, variables)?;
            if values.is_empty() {
                return Err(scanner.error(format!("'{property}' için değer yok")));
            }
            // The last declaration of a block may leave its `;` out.
            if !scanner.accept(';') && scanner.peek() != Some('}') {
                return Err(scanner.error("';' bekleniyordu"));
            }
            declarations.push(Declaration { property, values });
        }
    }

    /// The values of a declaration, up to (not including) its `;` or the block's `}`.
    fn parse_values(scanner: &mut Scanner<'_>, variables: &HashMap<String, Vec<Value>>) -> Result<Vec<Value>, ThemeError> {
        let mut values = Vec::new();
        loop {
            scanner.skip_blank();
            match scanner.peek() {
                Some(';' | '}') | None => return Ok(values),
                Some('"') => values.push(Value::Text(scanner.quoted_text()?)),
                Some('#') => {
                    scanner.advance();
                    let digits = scanner.take_while(|character| character.is_ascii_alphanumeric());
                    values.push(Value::color_from_hexadecimal(digits).ok_or_else(|| scanner.error(format!("renk çözülemedi: '#{digits}' (#rgb, #rrggbb ya da #rrggbbaa)")))?);
                }
                Some('$') => {
                    scanner.advance();
                    let name = scanner.name("değişken adı")?;
                    values.extend(variables.get(name).ok_or_else(|| scanner.error(format!("tanımlanmamış değişken: '${name}'")))?.iter().cloned());
                }
                Some(character) if character.is_ascii_digit() || character == '-' || character == '.' => values.push(Self::parse_number(scanner)?),
                Some(_) => values.push(Value::Keyword(scanner.name("değer")?.to_owned())),
            }
        }
    }

    fn parse_number(scanner: &mut Scanner<'_>) -> Result<Value, ThemeError> {
        let sign = if scanner.accept('-') { -1.0 } else { 1.0 };
        let digits = scanner.take_while(|character| character.is_ascii_digit() || character == '.');
        let number: f32 = digits.parse().map_err(|_| scanner.error(format!("sayı çözülemedi: '{digits}'")))?;
        if scanner.accept('%') {
            return Ok(Value::Percent(sign * number / 100.0));
        }
        // `px` says what a plain number already means.
        let unit = scanner.take_while(char::is_alphabetic);
        if !unit.is_empty() && unit != "px" {
            return Err(scanner.error(format!("bilinmeyen birim: '{unit}'")));
        }
        Ok(Value::Number(sign * number))
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/stylesheet.rs"]
mod tests;
