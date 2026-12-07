//! The `Group <name> { key value... / 1 a b c / 2 ... }` text format of the legacy data files (spawn groups,
//! monster drops): blocks of lines, each line a key followed by fields.

/// One `Group ... { ... }` block: the lines inside as lower-cased key and the fields after it.
pub struct Block {
    lines: Vec<(String, Vec<String>)>,
}

impl Block {
    pub fn value_of(&self, key: &str) -> Option<&Vec<String>> {
        self.lines.iter().find(|(line_key, _)| line_key == key).map(|(_, fields)| fields)
    }

    /// The lines whose key is a number (`1`, `2`, ...), in file order.
    pub fn numbered_values(&self) -> impl Iterator<Item = &Vec<String>> {
        self.lines.iter().filter(|(key, _)| key.chars().all(|character| character.is_ascii_digit())).map(|(_, fields)| fields)
    }
}

pub fn blocks(text: &str) -> Vec<Block> {
    let mut result = Vec::new();
    let mut current: Option<Block> = None;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        match line {
            "{" => current = Some(Block { lines: Vec::new() }),
            "}" => result.extend(current.take()),
            _ => {
                if let Some(block) = current.as_mut() {
                    let mut fields = line.split_whitespace().map(str::to_string);
                    if let Some(key) = fields.next() {
                        block.lines.push((key.to_lowercase(), fields.collect()));
                    }
                }
            }
        }
    }
    result
}

