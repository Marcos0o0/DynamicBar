#[derive(Default)]
pub struct Query {
    terms: Vec<String>,
}
impl Query {
    pub fn new(value: &str) -> Self {
        Self {
            terms: value.split_whitespace().map(fold).collect(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }
    pub fn matches(&self, value: &str) -> bool {
        if self.is_empty() {
            return true;
        }
        let value = fold(value);
        self.terms.iter().all(|term| value.contains(term))
    }
}

fn fold(value: &str) -> String {
    if value.is_ascii() {
        return value.to_ascii_lowercase();
    }
    #[cfg(windows)]
    let canonical = decompose(value);
    #[cfg(windows)]
    let value = canonical.as_deref().unwrap_or(value);
    let mut out = String::with_capacity(value.len());
    let mut latin = false;
    for c in value.chars().flat_map(char::to_lowercase) {
        // Spanish ñ remains a distinct letter, including its decomposed spelling.
        if c == '\u{303}' && latin && out.ends_with('n') {
            out.pop();
            out.push('ñ');
            continue;
        }
        if ('\u{300}'..='\u{36f}').contains(&c) && latin {
            continue;
        }
        let c = match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        };
        latin = c.is_ascii_alphabetic() || c == 'ñ';
        out.push(c);
    }
    out
}

#[cfg(windows)]
fn decompose(value: &str) -> Option<String> {
    use windows::Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, GetLastError},
        Globalization::{NormalizationD, NormalizeString},
    };
    let source: Vec<_> = value.encode_utf16().collect();
    i32::try_from(source.len()).ok()?;
    let mut capacity = unsafe { NormalizeString(NormalizationD, &source, None) };
    for _ in 0..3 {
        if capacity <= 0 {
            return None;
        }
        let mut output = vec![0u16; capacity as usize];
        let written = unsafe { NormalizeString(NormalizationD, &source, Some(&mut output)) };
        if written > 0 {
            return String::from_utf16(&output[..written as usize]).ok();
        }
        if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
            return None;
        }
        capacity = written.checked_neg()?;
    }
    None
}
