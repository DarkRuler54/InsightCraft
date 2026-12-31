//! Inline leading literal let bindings before parsing a table pipeline. Always
//! operate on lexer tokens, never splice source text or evaluate expressions.
use super::*;
use std::collections::HashMap;

fn symbol(tokens: &[Token], i: usize) -> &str {
    tokens
        .get(i)
        .filter(|token| matches!(token.kind, TokenKind::Punctuation | TokenKind::Word))
        .map_or("", |t| &t.value)
}
fn literal_end(tokens: &[Token], i: usize) -> Option<usize> {
    if matches!(tokens.get(i)?.kind, TokenKind::Text | TokenKind::Number) {
        return Some(i + 1);
    }
    match symbol(tokens, i) {
        "-" if tokens.get(i + 1)?.kind == TokenKind::Number => Some(i + 2),
        "null" | "true" | "false" => Some(i + 1),
        "#date"
            if symbol(tokens, i + 1) == "("
                && symbol(tokens, i + 3) == ","
                && symbol(tokens, i + 5) == ","
                && symbol(tokens, i + 7) == ")"
                && [2, 4, 6]
                    .iter()
                    .all(|off| tokens[i + off].kind == TokenKind::Number) =>
        {
            Some(i + 8)
        }
        _ => None,
    }
}
fn value_end(tokens: &[Token], mut i: usize) -> Option<usize> {
    if symbol(tokens, i) != "{" {
        return literal_end(tokens, i);
    }
    i += 1;
    if symbol(tokens, i) == "}" {
        return Some(i + 1);
    }
    for _ in 0..256 {
        i = literal_end(tokens, i)?;
        match symbol(tokens, i) {
            "}" => return Some(i + 1),
            "," => i += 1,
            _ => return None,
        }
    }
    None
}

pub(super) fn resolve(tokens: Vec<Token>) -> Res<Vec<Token>> {
    if symbol(&tokens, 0) != "let" {
        return Ok(tokens);
    }
    let mut constants = HashMap::new();
    let mut pos = 1;
    let mut more = true;
    while let Some(label) = tokens.get(pos) {
        if !matches!(label.kind, TokenKind::Name | TokenKind::Word)
            || symbol(&tokens, pos + 1) != "="
        {
            break;
        }
        let Some(end) = value_end(&tokens, pos + 2) else {
            break;
        };
        if !matches!(symbol(&tokens, end), "," | "in") {
            break;
        }
        if constants.len() >= MAX_STEPS {
            return Err(limit().into());
        }
        if label.value.contains('.')
            || matches!(
                label.value.as_str(),
                "" | "CurrentTable"
                    | "_"
                    | "let"
                    | "in"
                    | "if"
                    | "then"
                    | "else"
                    | "each"
                    | "type"
                    | "nullable"
                    | "true"
                    | "false"
                    | "null"
                    | "and"
                    | "or"
                    | "not"
                    | "try"
                    | "otherwise"
                    | "#date"
            )
            || constants
                .insert(label.value.as_str(), (&tokens[pos + 2..end], false))
                .is_some()
        {
            return Err(error_at(
                label.line,
                tr(
                    "Ungültiger oder mehrfach definierter Parameter.",
                    "Invalid or duplicate parameter.",
                ),
            ));
        }
        more = symbol(&tokens, end) == ",";
        pos = end + 1;
        if !more {
            break;
        }
    }
    if constants.is_empty() {
        return Ok(tokens);
    }
    let mut out = Vec::new();
    if more {
        out.push(tokens[0].clone());
    }
    let mut brackets = 0usize;
    let mut bytes = 0usize;
    for (i, t) in tokens.iter().enumerate().skip(pos) {
        // Field names, options records, quoted text and function names must
        // never be interpreted as parameter references.
        let mut values = std::slice::from_ref(t);
        if brackets == 0
            && matches!(t.kind, TokenKind::Word | TokenKind::Name)
            && symbol(&tokens, i + 1) != "("
        {
            if let Some((literal, used)) = constants.get_mut(t.value.as_str()) {
                values = literal;
                *used = true;
            }
        }
        match symbol(&tokens, i) {
            "[" => brackets += 1,
            "]" => brackets = brackets.saturating_sub(1),
            _ => (),
        }
        for value in values {
            bytes += value.value.len();
            if out.len() >= 32_768 || bytes > MAX_BYTES {
                return Err(limit().into());
            }
            let mut item = value.clone();
            item.line = t.line;
            out.push(item);
        }
    }
    if constants.values().any(|(_, used)| !*used) {
        return Err(tr(
            "Jeden Parameter mindestens einmal verwenden.",
            "Use each parameter at least once.",
        )
        .into());
    }
    Ok(out)
}

/// Ranges into the original UTF-8 text. Edits preserve comments, quotation
/// marks in neighbouring expressions and whitespace outside the literal.
pub(super) fn slots(tokens: &[Token]) -> Vec<(String, std::ops::Range<usize>)> {
    let mut slots = vec![];
    if symbol(tokens, 0) != "let" {
        return slots;
    }
    let mut p = 1;
    while let Some(t) = tokens.get(p) {
        if !matches!(t.kind, TokenKind::Name | TokenKind::Word)
            || symbol(tokens, p + 1) != "="
            || slots.len() >= MAX_STEPS
        {
            break;
        }
        let Some(end) = value_end(tokens, p + 2) else {
            break;
        };
        if !matches!(symbol(tokens, end), "," | "in") {
            break;
        }
        slots.push((
            t.value.clone(),
            tokens[p + 2].span.start..tokens[end - 1].span.end,
        ));
        if symbol(tokens, end) == "in" {
            break;
        }
        p = end + 1;
    }
    slots
}
