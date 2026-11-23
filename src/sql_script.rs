pub(crate) fn split_sql(source: &str) -> Vec<&str> {
    let bytes = source.as_bytes();
    let mut statements = Vec::new();
    let mut start = 0;
    let mut index = 0;
    let mut state = SqlState::Normal;
    while index < bytes.len() {
        if matches!(&state, SqlState::Normal)
            && let Some((end, delimiter)) = dollar_quote_delimiter(bytes, index)
        {
            state = SqlState::DollarQuoted(delimiter);
            index = end;
            continue;
        }
        let byte = bytes[index];
        match &state {
            SqlState::Normal => match byte {
                b'\'' => state = SqlState::SingleQuoted,
                b'"' => state = SqlState::DoubleQuoted,
                b'-' if bytes.get(index + 1) == Some(&b'-') => {
                    state = SqlState::LineComment;
                    index += 1;
                }
                b'/' if bytes.get(index + 1) == Some(&b'*') => {
                    state = SqlState::BlockComment;
                    index += 1;
                }
                b';' => {
                    let statement = source[start..index].trim();
                    if !statement.is_empty() {
                        statements.push(statement);
                    }
                    start = index + 1;
                }
                _ => {}
            },
            SqlState::SingleQuoted if byte == b'\'' => {
                if bytes.get(index + 1) == Some(&b'\'') {
                    index += 1;
                } else {
                    state = SqlState::Normal;
                }
            }
            SqlState::DoubleQuoted if byte == b'"' => {
                if bytes.get(index + 1) == Some(&b'"') {
                    index += 1;
                } else {
                    state = SqlState::Normal;
                }
            }
            SqlState::LineComment if byte == b'\n' => state = SqlState::Normal,
            SqlState::BlockComment if byte == b'*' && bytes.get(index + 1) == Some(&b'/') => {
                state = SqlState::Normal;
                index += 1;
            }
            SqlState::DollarQuoted(delimiter) if bytes[index..].starts_with(delimiter) => {
                index += delimiter.len();
                state = SqlState::Normal;
                continue;
            }
            _ => {}
        }
        index += 1;
    }
    let statement = source[start..].trim();
    if !statement.is_empty() {
        statements.push(statement);
    }
    statements
}

fn dollar_quote_delimiter(bytes: &[u8], index: usize) -> Option<(usize, Vec<u8>)> {
    if bytes.get(index) != Some(&b'$') {
        return None;
    }
    let end = bytes[index + 1..].iter().position(|byte| *byte == b'$')? + index + 1;
    let tag = &bytes[index + 1..end];
    if !tag.is_empty()
        && (!tag[0].is_ascii_alphabetic() && tag[0] != b'_'
            || !tag[1..]
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_'))
    {
        return None;
    }
    let delimiter = bytes[index..=end].to_vec();
    Some((end + 1, delimiter))
}

#[derive(Clone)]
enum SqlState {
    Normal,
    SingleQuoted,
    DoubleQuoted,
    LineComment,
    BlockComment,
    DollarQuoted(Vec<u8>),
}
