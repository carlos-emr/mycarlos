//! The Windows installer's "Open with" and "Send to" entries (#23) offer myCarlos as an EXTRA app
//! for PDFs, never the default PDF viewer, and the uninstaller takes away every entry it added.
//!
//! This reads `windows/hooks.nsh` (the Tauri NSIS installer hooks) and the bundle configuration, so
//! that a mistake fails on every platform, not only on the Windows runner that installs the app
//! (tests/native-windows/open-with-send-to.spec.ts does that):
//!
//! - nothing writes the default value of `Software\Classes\.pdf`, or touches Explorer's
//!   `UserChoice`, and `bundle.fileAssociations` (whose NSIS macro writes that default) is not set
//!   for Windows;
//! - the ProgID's open command passes the file's path as one quoted argument, and is named under
//!   `.pdf\OpenWithProgids`;
//! - every registry value or key the install hook writes, and every shortcut it makes, is removed
//!   by the uninstall hook (a value by name, or a key that holds it);
//! - the uninstall hook removes the "Open with" entries only when they point at this installation,
//!   comparing with the very command the install hook wrote.
//!
//! The checks work on text, so the tests below feed them made-up hooks to show each one fires.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// One NSIS statement: the instruction and its arguments, quotes removed and `$\"` read as `"`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Statement {
    instruction: String,
    args: Vec<String>,
}

/// Splits one line into an instruction and arguments, as NSIS does for the forms used here:
/// arguments are separated by spaces, a double-quoted argument may hold spaces, and `$\"` inside it
/// is a literal quote. A `;` outside quotes starts a comment.
fn statement(line: &str) -> Option<Statement> {
    let mut words = Vec::new();
    let mut chars = line.trim().chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        match chars.peek() {
            None | Some(';') => break,
            Some('"') => {
                chars.next();
                let mut word = String::new();
                loop {
                    match chars.next() {
                        None | Some('"') => break,
                        Some('$') if chars.peek() == Some(&'\\') => {
                            chars.next();
                            match chars.next() {
                                Some('"') => word.push('"'),
                                Some(other) => {
                                    word.push('$');
                                    word.push('\\');
                                    word.push(other);
                                }
                                None => word.push_str("$\\"),
                            }
                        }
                        Some(c) => word.push(c),
                    }
                }
                words.push(word);
            }
            Some(_) => {
                let mut word = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() {
                        break;
                    }
                    word.push(c);
                    chars.next();
                }
                words.push(word);
            }
        }
    }
    let mut words = words.into_iter();
    Some(Statement {
        instruction: words.next()?,
        args: words.collect(),
    })
}

/// The `!define`s of the file (name to value), and each macro's statements with `${NAME}` replaced
/// by those values (the installer's own defines, such as `${PRODUCTNAME}`, are left as they are).
struct Hooks {
    macros: BTreeMap<String, Vec<Statement>>,
}

fn parse(text: &str) -> Hooks {
    let mut defines: Vec<(String, String)> = Vec::new();
    let mut macros = BTreeMap::new();
    let mut current: Option<(String, Vec<Statement>)> = None;
    for line in text.lines() {
        let Some(mut found) = statement(line) else {
            continue;
        };
        for arg in &mut found.args {
            for (name, value) in &defines {
                *arg = arg.replace(&format!("${{{name}}}"), value);
            }
        }
        match found.instruction.as_str() {
            "!define" if current.is_none() => {
                if let [name, value] = found.args.as_slice() {
                    defines.push((name.clone(), value.clone()));
                }
            }
            "!macro" => current = Some((found.args[0].clone(), Vec::new())),
            "!macroend" => {
                let (name, body) = current.take().expect("!macroend without !macro");
                macros.insert(name, body);
            }
            _ => {
                if let Some((_, body)) = current.as_mut() {
                    body.push(found);
                }
            }
        }
    }
    Hooks { macros }
}

impl Hooks {
    fn body(&self, name: &str) -> &[Statement] {
        self.macros.get(name).map(Vec::as_slice).unwrap_or(&[])
    }
}

fn is_pdf_key(key: &str) -> bool {
    key.eq_ignore_ascii_case(r"Software\Classes\.pdf")
}

/// The command a ProgID's open verb runs: the installed program, then the file as ONE argument.
const OPEN_COMMAND: &str = r#""$INSTDIR\${MAINBINARYNAME}.exe" "%1""#;

/// What is wrong with the hooks, as sentences; empty when they keep every rule above.
fn problems(hooks_text: &str, bundle_config: &serde_json::Value) -> Vec<String> {
    let hooks = parse(hooks_text);
    let install = hooks.body("NSIS_HOOK_POSTINSTALL");
    // The uninstall's own statements only: MYCARLOS_DELETE_KEY_IF_EMPTY removes a .pdf key only
    // when it is empty, so it never counts as removing a value written there.
    let uninstall = hooks.body("NSIS_HOOK_POSTUNINSTALL");
    let mut found = Vec::new();

    // Statements only (anywhere in the file, inside a macro or not): a comment may name it.
    if hooks_text
        .lines()
        .filter_map(statement)
        .any(|s| s.args.iter().any(|arg| arg.contains("UserChoice")))
    {
        found.push("the hooks touch Explorer's UserChoice".to_owned());
    }
    if bundle_config
        .pointer("/bundle/fileAssociations")
        .is_some_and(|value| !value.is_null())
    {
        found.push(
            "bundle.fileAssociations is set for Windows: its NSIS macro makes the app the default"
                .to_owned(),
        );
    }

    let mut writes: Vec<(String, String)> = Vec::new();
    let mut shortcuts = Vec::new();
    let mut progid_commands = BTreeMap::new();
    let mut open_with = Vec::new();
    for s in install {
        match (s.instruction.as_str(), s.args.as_slice()) {
            ("WriteRegStr" | "WriteRegDWORD" | "WriteRegExpandStr", [_root, key, name, value]) => {
                if is_pdf_key(key) && name.is_empty() {
                    found.push(format!(
                        "the install writes the default value of .pdf ({value}): that makes it the default viewer"
                    ));
                }
                if let Some(progid) = key
                    .strip_prefix(r"Software\Classes\")
                    .and_then(|rest| rest.strip_suffix(r"\shell\open\command"))
                {
                    progid_commands.insert(progid.to_owned(), value.clone());
                }
                if key.eq_ignore_ascii_case(r"Software\Classes\.pdf\OpenWithProgids") {
                    open_with.push(name.clone());
                }
                writes.push((key.clone(), name.clone()));
            }
            ("CreateShortcut", [link, ..]) => shortcuts.push(link.clone()),
            _ => {}
        }
    }

    if open_with.is_empty() {
        found.push("no ProgID is named under .pdf\\OpenWithProgids".to_owned());
    }
    for progid in &open_with {
        match progid_commands.get(progid) {
            None => found.push(format!(
                "{progid} is offered for PDFs but has no open command"
            )),
            Some(command) if command != OPEN_COMMAND => found.push(format!(
                "{progid}'s open command is {command}, not {OPEN_COMMAND}"
            )),
            Some(_) => {}
        }
    }
    if !shortcuts.iter().any(|link| link.starts_with("$SENDTO\\")) {
        found.push("no Send To shortcut is made".to_owned());
    }

    let removes_value = |key: &str, name: &str| {
        uninstall
            .iter()
            .any(|s| match (s.instruction.as_str(), s.args.as_slice()) {
                ("DeleteRegValue", [_root, k, n]) => k.eq_ignore_ascii_case(key) && n == name,
                ("DeleteRegKey", [_root, k]) => {
                    let k = k.to_ascii_lowercase();
                    let key = key.to_ascii_lowercase();
                    key == k || key.starts_with(&format!("{k}\\"))
                }
                _ => false,
            })
    };
    for (key, name) in &writes {
        if !removes_value(key, name) {
            found.push(format!(
                "the uninstall leaves {key} [{}] behind",
                if name.is_empty() { "(default)" } else { name }
            ));
        }
    }
    for link in &shortcuts {
        let deleted = uninstall
            .iter()
            .any(|s| s.instruction == "Delete" && s.args.first() == Some(link));
        if !deleted {
            found.push(format!("the uninstall leaves the shortcut {link} behind"));
        }
    }
    // The uninstall compares the ProgID's command with this installation's before removing it.
    for progid in &open_with {
        let guarded = uninstall
            .iter()
            .any(|s| s.instruction == "${If}" && s.args.iter().any(|arg| arg == OPEN_COMMAND));
        let read = uninstall.iter().any(|s| {
            s.instruction == "ReadRegStr"
                && s.args.get(2).is_some_and(|key| {
                    key == &format!(r"Software\Classes\{progid}\shell\open\command")
                })
        });
        if !(guarded && read) {
            found.push(format!(
                "the uninstall does not check that {progid} is this installation's before removing it"
            ));
        }
    }
    found
}

fn real_hooks() -> String {
    fs::read_to_string(manifest_dir().join("windows/hooks.nsh")).unwrap()
}

/// The Windows bundle configuration: tauri.conf.json with tauri.windows.conf.json, if there is one,
/// merged over it (as the CLI does, one level deep for `bundle`).
fn windows_bundle_config() -> serde_json::Value {
    let read = |name: &str| -> Option<serde_json::Value> {
        fs::read_to_string(manifest_dir().join(name))
            .ok()
            .map(|text| serde_json::from_str(&text).unwrap())
    };
    let mut config = read("tauri.conf.json").unwrap();
    if let Some(windows) = read("tauri.windows.conf.json") {
        if let (Some(base), Some(over)) = (
            config.get_mut("bundle").and_then(|b| b.as_object_mut()),
            windows.get("bundle").and_then(|b| b.as_object()),
        ) {
            for (key, value) in over {
                base.insert(key.clone(), value.clone());
            }
        }
    }
    config
}

#[test]
fn the_installer_offers_an_extra_pdf_app_and_its_uninstaller_takes_everything_back() {
    let problems = problems(&real_hooks(), &windows_bundle_config());
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn the_hooks_name_one_progid_under_open_with_and_a_send_to_shortcut() {
    let hooks = parse(&real_hooks());
    let install = hooks.body("NSIS_HOOK_POSTINSTALL");
    let open_with: Vec<_> = install
        .iter()
        .filter(|s| {
            s.instruction == "WriteRegStr" && s.args[1] == r"Software\Classes\.pdf\OpenWithProgids"
        })
        .map(|s| s.args[2].as_str())
        .collect();
    assert_eq!(open_with, ["ca.carlos.mycarlos.pdf"]);
    assert!(install.iter().any(|s| s.instruction == "CreateShortcut"
        && s.args
            == [
                r"$SENDTO\${PRODUCTNAME}.lnk",
                r"$INSTDIR\${MAINBINARYNAME}.exe"
            ]));
}

/// Made-up hooks: the real file with one line changed, each change caught by its own rule.
#[test]
fn each_rule_fires_on_hooks_that_break_it() {
    let real = real_hooks();
    let config = windows_bundle_config();
    let changed = |from: &str, to: &str| {
        assert!(
            real.contains(from),
            "the real hooks no longer hold {from:?}"
        );
        problems(&real.replacen(from, to, 1), &config)
    };
    let says = |found: Vec<String>, part: &str| {
        assert!(
            found.iter().any(|p| p.contains(part)),
            "expected a problem containing {part:?}, got {found:#?}"
        );
    };

    // Made the default PDF viewer.
    says(
        changed(
            r#"  WriteRegStr SHCTX "${MYCARLOS_PDF_OPEN_WITH_KEY}" "${MYCARLOS_PDF_PROGID}" """#,
            r#"  WriteRegStr SHCTX "Software\Classes\.pdf" "" "${MYCARLOS_PDF_PROGID}""#,
        ),
        "default value of .pdf",
    );
    // Explorer's own choice touched.
    says(
        changed(
            "  ; Tell Explorer the associations changed",
            r#"  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice"
  ; Tell Explorer the associations changed"#,
        ),
        "UserChoice",
    );
    // ...but a comment that names it is not a statement (the real file's header does).
    assert!(real.contains("; nothing touches Explorer's UserChoice"));
    assert!(changed(
        "  ; Tell Explorer the associations changed",
        "  ; never DeleteRegKey ...\\UserChoice\n  ; Tell Explorer the associations changed",
    )
    .is_empty());
    // The OpenWithProgids value is left behind.
    says(
        changed(
            r#"    DeleteRegValue SHCTX "${MYCARLOS_PDF_OPEN_WITH_KEY}" "${MYCARLOS_PDF_PROGID}""#,
            "",
        ),
        "OpenWithProgids [ca.carlos.mycarlos.pdf]",
    );
    // The ProgID is left behind.
    says(
        changed(r#"    DeleteRegKey SHCTX "${MYCARLOS_PDF_PROGID_KEY}""#, ""),
        r"Software\Classes\ca.carlos.mycarlos.pdf",
    );
    // The Send To shortcut is left behind.
    says(
        changed(r#"    Delete "$SENDTO\${PRODUCTNAME}.lnk""#, ""),
        "shortcut",
    );
    // No Send To shortcut at all.
    says(
        changed(
            r#"  CreateShortcut "$SENDTO\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe""#,
            "",
        ),
        "no Send To shortcut",
    );
    // The path is not one quoted argument (a path with spaces would be split).
    says(
        changed(
            r#""$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
  WriteRegStr SHCTX "${MYCARLOS_PDF_OPEN_WITH_KEY}""#,
            r#""$\"$INSTDIR\${MAINBINARYNAME}.exe$\" %1"
  WriteRegStr SHCTX "${MYCARLOS_PDF_OPEN_WITH_KEY}""#,
        ),
        "open command",
    );
    // Not offered under OpenWithProgids at all.
    says(
        changed(
            r#"  WriteRegStr SHCTX "${MYCARLOS_PDF_OPEN_WITH_KEY}" "${MYCARLOS_PDF_PROGID}" """#,
            "",
        ),
        "no ProgID",
    );
    // The uninstall removes another installation's entries (no check of the command).
    says(
        changed(
            r#"  ${If} $R7 == "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\"""#,
            "  ${If} 1 == 1",
        ),
        "is this installation's",
    );
    // Tauri's file associations turned on for Windows.
    let mut associated = config.clone();
    associated["bundle"]["fileAssociations"] =
        serde_json::json!([{ "ext": ["pdf"], "mimeType": "application/pdf" }]);
    says(problems(&real, &associated), "bundle.fileAssociations");
}

#[test]
fn nsis_arguments_are_read_with_their_quotes_and_escapes() {
    assert_eq!(
        statement(r#"  WriteRegStr SHCTX "A B" "" "$\"x y$\" $\"%1$\"" ; note"#),
        Some(Statement {
            instruction: "WriteRegStr".into(),
            args: vec![
                "SHCTX".into(),
                "A B".into(),
                String::new(),
                r#""x y" "%1""#.into()
            ],
        })
    );
    assert_eq!(statement("   ; only a comment"), None);
    assert_eq!(statement(""), None);
}
