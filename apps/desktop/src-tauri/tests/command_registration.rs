//! Guard the Tauri command inventory against handler drift.
//!
//! Command definitions in src/**/*.rs are direct named functions with
//! #[tauri::command] attributes, sometimes with arguments. The scan also
//! recognizes #[command] when tauri::command is imported in that file. It
//! masks comments, normal/raw strings, and character literals first because
//! demo.rs contains a command-shaped string fixture. Every current handler
//! name maps to a directly attributed function; the updater wrapper's separate
//! appended tail is scanned as well, so no registered name needs an
//! unscanned macro-generated definition or re-export.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const COMMON_BEGIN: &str = "// COMMAND_REGISTRATION_COMMON_BEGIN";
const COMMON_END: &str = "// COMMAND_REGISTRATION_COMMON_END";
const DEV_BEGIN: &str = "// COMMAND_REGISTRATION_DEV_BEGIN";
const DEV_END: &str = "// COMMAND_REGISTRATION_DEV_END";
const UPDATER_BEGIN: &str = "// COMMAND_REGISTRATION_UPDATER_BEGIN";
const UPDATER_END: &str = "// COMMAND_REGISTRATION_UPDATER_END";

// Only commands defined today but intentionally absent from all handler paths
// belong here. Each entry needs a reason; none are currently unregistered.
const EXEMPT: &[(&str, &str)] = &[];

// Use only for registered paths that cannot be matched to a direct attributed
// function by this source scan, such as a macro-generated command or re-export.
const KNOWN_UNSCANNED: &[(&str, &str)] = &[];

#[test]
fn every_tauri_command_is_registered_exactly_in_its_build_shape() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let source_dir = manifest_dir.join("src");
    let mut rust_files = Vec::new();
    collect_rust_files(&source_dir, &mut rust_files);
    rust_files.sort();

    let mut defined = HashSet::new();
    for path in rust_files {
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
        defined.extend(command_function_names(&source));
    }

    let lib_path = source_dir.join("lib.rs");
    let lib = fs::read_to_string(&lib_path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", lib_path.display()));
    let common = marked_entry_names(&lib, COMMON_BEGIN, COMMON_END);
    let dev_only = marked_entry_names(&lib, DEV_BEGIN, DEV_END);
    let updater = marked_entry_names(&lib, UPDATER_BEGIN, UPDATER_END);

    assert_unique("shared", &common);
    assert_unique("dev-only", &dev_only);
    assert_unique("updater wrapper", &updater);

    let common_names: HashSet<_> = common.iter().cloned().collect();
    for name in &dev_only {
        assert!(
            !common_names.contains(name),
            "dev-only command {name} also appears in the shared list"
        );
    }

    let mut registered = HashSet::new();
    for name in common.iter().chain(&dev_only).chain(&updater) {
        assert!(
            registered.insert(name.clone()),
            "command {name} appears in more than one registration list"
        );
    }

    let exempt: HashSet<_> = EXEMPT.iter().map(|(name, _)| *name).collect();
    for (name, reason) in EXEMPT {
        assert!(
            !reason.trim().is_empty() && !reason.contains('\n'),
            "EXEMPT entry {name} needs a one-line reason"
        );
        assert!(
            !registered.contains(*name),
            "EXEMPT command {name} is registered now; remove the stale exemption"
        );
        assert!(
            defined.contains(*name),
            "EXEMPT command {name} no longer has an attributed function"
        );
    }

    let known_unscanned: HashSet<_> = KNOWN_UNSCANNED.iter().map(|(name, _)| *name).collect();
    for (name, reason) in KNOWN_UNSCANNED {
        assert!(
            !reason.trim().is_empty() && !reason.contains('\n'),
            "KNOWN_UNSCANNED entry {name} needs a one-line reason"
        );
        assert!(
            registered.contains(*name),
            "KNOWN_UNSCANNED command {name} is no longer registered"
        );
        assert!(
            !defined.contains(*name),
            "KNOWN_UNSCANNED command {name} is now visible to the source scan"
        );
    }

    for name in &defined {
        assert!(
            registered.contains(name) || exempt.contains(name.as_str()),
            "command function {name} has no shared, dev-only, updater, or EXEMPT entry"
        );
    }
    for name in &registered {
        assert!(
            defined.contains(name) || known_unscanned.contains(name.as_str()),
            "registered command {name} has no attributed function or KNOWN_UNSCANNED reason"
        );
    }
}

fn collect_rust_files(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", directory.display()))
    {
        let entry = entry.expect("failed to read a source directory entry");
        let path = entry.path();
        let file_type = entry
            .file_type()
            .unwrap_or_else(|error| panic!("failed to inspect {}: {error}", path.display()));

        if file_type.is_dir() {
            collect_rust_files(&path, files);
        } else if file_type.is_file()
            && path.extension().and_then(|extension| extension.to_str()) == Some("rs")
        {
            files.push(path);
        }
    }
}

fn marked_entry_names(source: &str, begin: &str, end: &str) -> Vec<String> {
    let start = source
        .find(begin)
        .unwrap_or_else(|| panic!("missing registration marker {begin}"))
        + begin.len();
    let end = start
        + source[start..]
            .find(end)
            .unwrap_or_else(|| panic!("missing registration marker {end}"));
    parse_entry_names(&source[start..end])
}

fn parse_entry_names(section: &str) -> Vec<String> {
    let chars = mask_non_code(section);
    let mut names = Vec::new();
    let mut start = 0;
    let mut square = 0;
    let mut round = 0;
    let mut curly = 0;

    for index in 0..chars.len() {
        match chars[index] {
            '[' => square += 1,
            ']' => square -= 1,
            '(' => round += 1,
            ')' => round -= 1,
            '{' => curly += 1,
            '}' => curly -= 1,
            ',' if square == 0 && round == 0 && curly == 0 => {
                push_entry_name(&chars[start..index], &mut names);
                start = index + 1;
            }
            _ => {}
        }
    }
    push_entry_name(&chars[start..], &mut names);
    names
}

fn push_entry_name(entry: &[char], names: &mut Vec<String>) {
    let mut start = 0;
    skip_whitespace(entry, &mut start);

    while start + 1 < entry.len() && entry[start] == '#' && entry[start + 1] == '[' {
        let close = matching_delimiter(entry, start + 1, '[', ']')
            .expect("unterminated command entry attribute");
        start = close + 1;
        skip_whitespace(entry, &mut start);
    }

    let path: String = entry[start..].iter().collect();
    let path = path.trim();
    if path.is_empty() {
        return;
    }
    let name = path.rsplit("::").next().unwrap_or(path).trim();
    assert!(
        is_identifier(name),
        "registration entry does not end in a function path: {path}"
    );
    names.push(name.to_owned());
}

fn assert_unique(label: &str, names: &[String]) {
    let mut seen = HashSet::new();
    for name in names {
        assert!(seen.insert(name), "duplicate {label} command entry: {name}");
    }
}

fn command_function_names(source: &str) -> HashSet<String> {
    let masked = mask_non_code(source);
    let has_bare_command_import = imports_bare_command(&masked);
    let mut names = HashSet::new();
    let mut index = 0;

    while index + 1 < masked.len() {
        if masked[index] != '#' || masked[index + 1] != '[' {
            index += 1;
            continue;
        }

        let close = matching_delimiter(&masked, index + 1, '[', ']')
            .expect("unterminated Rust attribute in source");
        let attribute: String = masked[index + 2..close].iter().collect();
        if is_command_attribute(&attribute, has_bare_command_import) {
            let name = function_name_after(&masked, close + 1)
                .unwrap_or_else(|| panic!("command attribute has no named function: {attribute}"));
            names.insert(name);
        }
        index = close + 1;
    }
    names
}

fn is_command_attribute(attribute: &str, has_bare_command_import: bool) -> bool {
    let attribute = attribute.trim();
    attribute == "tauri::command"
        || attribute.starts_with("tauri::command(")
        || (has_bare_command_import
            && (attribute == "command" || attribute.starts_with("command(")))
}

fn imports_bare_command(source: &[char]) -> bool {
    let mut index = 0;
    while index + 3 <= source.len() {
        if source[index] != 'u'
            || source[index + 1] != 's'
            || source[index + 2] != 'e'
            || (index > 0 && is_identifier_continue(source[index - 1]))
            || (index + 3 < source.len() && is_identifier_continue(source[index + 3]))
        {
            index += 1;
            continue;
        }

        let mut end = index + 3;
        while end < source.len() && source[end] != ';' {
            end += 1;
        }
        let statement: String = source[index + 3..end]
            .iter()
            .filter(|character| !character.is_whitespace())
            .collect();

        if statement == "tauri::command" || statement == "tauri::commandascommand" {
            return true;
        }
        if let Some(items) = statement
            .strip_prefix("tauri::{")
            .and_then(|items| items.strip_suffix('}'))
        {
            if items.split(',').any(import_item_is_command) {
                return true;
            }
        }
        index = end.saturating_add(1);
    }
    false
}

fn import_item_is_command(item: &str) -> bool {
    let mut parts = item.split("as");
    let imported = parts.next().unwrap_or_default();
    let alias = parts.next();
    imported == "command" && alias.is_none_or(|alias| alias == "command")
}

fn function_name_after(source: &[char], start: usize) -> Option<String> {
    for index in start..source.len().saturating_sub(1) {
        if source[index] != 'f'
            || source[index + 1] != 'n'
            || (index > 0 && is_identifier_continue(source[index - 1]))
            || (index + 2 < source.len() && is_identifier_continue(source[index + 2]))
        {
            continue;
        }

        let mut name_start = index + 2;
        skip_whitespace(source, &mut name_start);
        if name_start + 1 < source.len()
            && source[name_start] == 'r'
            && source[name_start + 1] == '#'
        {
            name_start += 2;
        }
        let mut name_end = name_start;
        while name_end < source.len() && is_identifier_continue(source[name_end]) {
            name_end += 1;
        }
        if name_end > name_start {
            return Some(source[name_start..name_end].iter().collect());
        }
    }
    None
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_alphabetic())
        && chars.all(is_identifier_continue)
}

fn is_identifier_continue(character: char) -> bool {
    character == '_' || character.is_alphanumeric()
}

fn skip_whitespace(source: &[char], index: &mut usize) {
    while *index < source.len() && source[*index].is_whitespace() {
        *index += 1;
    }
}

fn matching_delimiter(source: &[char], start: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    for (index, character) in source.iter().enumerate().skip(start) {
        if *character == open {
            depth += 1;
        } else if *character == close {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

fn mask_non_code(source: &str) -> Vec<char> {
    let chars: Vec<char> = source.chars().collect();
    let mut masked = chars.clone();
    let mut index = 0;

    while index < chars.len() {
        if chars[index] == '/' && chars.get(index + 1) == Some(&'/') {
            let mut end = index + 2;
            while end < chars.len() && chars[end] != '\n' {
                end += 1;
            }
            blank_non_newlines(&mut masked, index, end);
            index = end;
            continue;
        }

        if chars[index] == '/' && chars.get(index + 1) == Some(&'*') {
            let mut end = index + 2;
            let mut depth = 1;
            while end < chars.len() && depth > 0 {
                if chars[end] == '/' && chars.get(end + 1) == Some(&'*') {
                    depth += 1;
                    end += 2;
                } else if chars[end] == '*' && chars.get(end + 1) == Some(&'/') {
                    depth -= 1;
                    end += 2;
                } else {
                    end += 1;
                }
            }
            blank_non_newlines(&mut masked, index, end);
            index = end;
            continue;
        }

        if let Some(end) = raw_string_end(&chars, index) {
            blank_non_newlines(&mut masked, index, end);
            index = end;
            continue;
        }

        if chars[index] == '"' {
            let end = quoted_string_end(&chars, index);
            blank_non_newlines(&mut masked, index, end);
            index = end;
            continue;
        }

        if chars[index] == '\'' {
            if let Some(end) = character_literal_end(&chars, index) {
                blank_non_newlines(&mut masked, index, end);
                index = end;
                continue;
            }
        }

        index += 1;
    }
    masked
}

fn raw_string_end(source: &[char], start: usize) -> Option<usize> {
    if start > 0 && is_identifier_continue(source[start - 1]) {
        return None;
    }
    let raw_start = if source[start] == 'r' {
        start
    } else if source[start] == 'b' && source.get(start + 1) == Some(&'r') {
        start + 1
    } else {
        return None;
    };

    let mut quote = raw_start + 1;
    while quote < source.len() && source[quote] == '#' {
        quote += 1;
    }
    if source.get(quote) != Some(&'"') {
        return None;
    }
    let hashes = quote - raw_start - 1;
    let mut end = quote + 1;
    while end < source.len() {
        if source[end] == '"'
            && (0..hashes).all(|offset| source.get(end + 1 + offset) == Some(&'#'))
        {
            return Some(end + 1 + hashes);
        }
        end += 1;
    }
    Some(source.len())
}

fn quoted_string_end(source: &[char], start: usize) -> usize {
    let mut end = start + 1;
    while end < source.len() {
        if source[end] == '\\' {
            end = (end + 2).min(source.len());
        } else if source[end] == '"' {
            return end + 1;
        } else {
            end += 1;
        }
    }
    end
}

fn character_literal_end(source: &[char], start: usize) -> Option<usize> {
    let mut end = start + 1;
    if source.get(end) == Some(&'\\') {
        end += 1;
        match source.get(end) {
            Some('u') if source.get(end + 1) == Some(&'{') => {
                end += 2;
                while end < source.len() && source[end] != '}' {
                    end += 1;
                }
                if end < source.len() {
                    end += 1;
                }
            }
            Some('x') => end = (end + 3).min(source.len()),
            Some(_) => end += 1,
            None => return None,
        }
    } else if end < source.len() {
        end += 1;
    }
    (source.get(end) == Some(&'\'')).then_some(end + 1)
}

fn blank_non_newlines(source: &mut [char], start: usize, end: usize) {
    for character in &mut source[start..end] {
        if *character != '\n' && *character != '\r' {
            *character = ' ';
        }
    }
}
