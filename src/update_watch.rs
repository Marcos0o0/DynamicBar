use std::time::Duration;

pub const FIRST_CHECK: Duration = Duration::from_secs(60);
pub const NEXT_CHECK: Duration = Duration::from_secs(6 * 60 * 60);

fn version(text: &str) -> Option<[u16; 3]> {
    let mut result = [0; 3];
    let mut parts = text.split('.');
    for value in &mut result {
        let part = parts.next()?;
        if part.is_empty()
            || part.len() > 4
            || (part.len() > 1 && part.starts_with('0'))
            || !part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        *value = part.parse().ok()?;
    }
    parts.next().is_none().then_some(result)
}

pub struct Watch {
    newest: Option<[u16; 3]>,
}

impl Watch {
    pub fn new(current: &str) -> Self {
        Self {
            newest: version(current),
        }
    }

    pub fn accept(&mut self, output: &str) -> Option<String> {
        let candidate = output
            .strip_suffix("\r\n")
            .or_else(|| output.strip_suffix('\n'))
            .unwrap_or(output)
            .strip_prefix("available|")?;
        let parsed = version(candidate)?;
        if parsed <= self.newest? {
            return None;
        }
        self.newest = Some(parsed);
        Some(candidate.into())
    }
}
