const MAX_LABEL_CHARS: usize = 96;

pub(super) fn parse(output: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(output);
    let mut pretty = None;
    let mut name = None;
    let mut version = None;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value
            .trim()
            .trim_matches(|character| character == '"' || character == '\'');
        match key.trim() {
            "PRETTY_NAME" => pretty = Some(value.to_owned()),
            "NAME" => name = Some(value.to_owned()),
            "VERSION_ID" => version = Some(value.to_owned()),
            _ => {}
        }
    }
    let candidate = pretty
        .filter(|value| !value.is_empty())
        .map(|pretty| {
            // Some distros use their unversioned product name as PRETTY_NAME.
            if let Some(version) = version.as_deref().filter(|version| {
                name.as_deref() == Some(pretty.as_str())
                    && !version.is_empty()
                    && version
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || byte == b'.')
                    && !pretty.split_whitespace().any(|word| word == *version)
            }) {
                format!("{pretty} {version}")
            } else {
                pretty
            }
        })
        .or_else(|| {
            name.filter(|name| !name.is_empty())
                .map(|name| match version.as_deref() {
                    Some(version) if !version.is_empty() => format!("{name} {version}"),
                    _ => name,
                })
        })
        .or_else(|| {
            text.lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_owned)
        });
    sanitize(candidate)
}

fn sanitize(candidate: Option<String>) -> Option<String> {
    let mut value = candidate?;
    value.retain(|character| !character.is_control());
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    Some(value.chars().take(MAX_LABEL_CHARS).collect())
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn prefers_pretty_name() {
        assert_eq!(
            parse(b"NAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nPRETTY_NAME=\"Ubuntu 24.04 LTS\"\n"),
            Some("Ubuntu 24.04 LTS".to_owned())
        );
    }

    #[test]
    fn retains_the_numeric_version_of_an_unversioned_pretty_name() {
        assert_eq!(
            parse(
                b"NAME=\"openSUSE Tumbleweed\"\nPRETTY_NAME=\"openSUSE Tumbleweed\"\nVERSION_ID=\"20241023\"\n"
            )
            .as_deref(),
            Some("openSUSE Tumbleweed 20241023")
        );
        assert_eq!(
            parse(b"NAME=\"Example 2\"\nPRETTY_NAME=\"Example 2\"\nVERSION_ID=2").as_deref(),
            Some("Example 2")
        );
    }

    #[test]
    fn reads_distribution_name_without_optional_version_fields() {
        assert_eq!(
            parse(b"# system release\nID=alpine\nNAME=\"Alpine Linux\"\n").as_deref(),
            Some("Alpine Linux")
        );
    }

    #[test]
    fn falls_back_to_first_line_and_bounds_controls() {
        assert_eq!(
            parse(b"\nDarwin Kernel Version 24.0\n"),
            Some("Darwin Kernel Version 24.0".to_owned())
        );
        assert!(parse(&[b'x'; 200]).is_some_and(|value| value.len() == 96));
    }
}
