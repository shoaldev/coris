//! Secret files (`093`, `contracts/ui.md`): the list in Settings, the
//! question before one is sent, and the one that lets the commands of a
//! session read it. The request for one is drawn by `sandbox_view`.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use coris_agent::decisions::Setting;
use coris_agent::permissions::{Action, Level, PermissionValues};
use coris_agent::secrets::{self, Names};
use coris_agent::{Attachment, AttachmentSource, SessionId};
use gpui_kit::component::input::Input;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div,
};
use serde_json::Value;

use crate::Shell;
use crate::dialog;
use crate::general_view::GeneralScope;
use crate::permissions_view::{ScopeLayer, card, section};
use crate::theme::{self, color, size};
use crate::widgets::{Fonts, chip};

pub(crate) const SECRET_FILES: &str = "permissions.secret_files";
/// The page names no more files of a folder than this.
const MAX_FOUND: usize = 6;

/// What to do with the secret files of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sending {
    /// Not asked yet.
    Ask,
    /// The user said so.
    Send,
    LeaveOut,
}

type Answered = Rc<dyn Fn(Sending, &mut Window, &mut App)>;

/// The file of an attachment, by which it is secret or not.
pub(crate) fn file_of(attachment: &Attachment) -> Option<&Path> {
    match &attachment.source {
        AttachmentSource::File { path, .. } => Some(path),
        _ => None,
    }
}

pub(crate) fn name_of(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    coris_project::brings::plain(&name.unwrap_or_else(|| path.display().to_string()))
}

/// "Send .env.local to Claude Code?" Cancel is the default.
pub(crate) fn ask_before_sending(
    files: &[PathBuf],
    agent: &str,
    answered: Answered,
    window: &mut Window,
    cx: &mut App,
) {
    let mut names: Vec<String> = files.iter().map(|f| name_of(f)).collect();
    names.dedup();
    let (title, names, out) = match &*names {
        [one] => (
            format!("Send {one} to {agent}?"),
            Vec::new(),
            "Remove It and Send",
        ),
        many => (
            format!("Send {} secret files to {agent}?", many.len()),
            many.iter().cloned().map(SharedString::from).collect(),
            "Remove Them and Send",
        ),
    };
    let text = match files.len() {
        1 => "Its contents go to the agent and its provider. Coris does not keep them.",
        _ => "are sent whole to the agent and its provider. Coris does not keep them.",
    };
    let (send, leave) = (answered.clone(), answered);
    dialog::warning_or(
        title.into(),
        names,
        text.into(),
        ("Send", Rc::new(move |w, cx| send(Sending::Send, w, cx))),
        Some((out, Rc::new(move |w, cx| leave(Sending::LeaveOut, w, cx)))),
        window,
        cx,
    );
}

impl Shell {
    /// "Let Commands Read It…" under a command that could not.
    pub(crate) fn ask_open_to_commands(
        &mut self,
        id: &SessionId,
        file: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (shell, id) = (cx.entity().downgrade(), id.clone());
        dialog::warning(
            format!("Let commands read {}?", name_of(&file)).into(),
            Vec::new(),
            "Commands of this session can then read it from your next message on, and the agent \
             through them. What they print is saved with the chat."
                .into(),
            "Let Them Read It",
            Rc::new(move |_, cx| {
                let open = |this: &mut Shell, cx: &mut Context<Shell>| {
                    this.agents
                        .update(cx, |a, cx| a.open_to_commands(&id, file.clone(), cx))
                };
                shell.update(cx, open).ok();
            }),
            window,
            cx,
        );
    }

    /// Looks for the secret files of the open folders, for the page.
    pub(crate) fn find_secret_files(&mut self, cx: &mut Context<Self>) {
        let folders: Vec<(String, PathBuf, Names)> = self
            .permission_policies()
            .into_iter()
            .map(|(root, policy)| (self.folder_name(&root), root, policy.values.secret_files))
            .collect();
        self.permissions_page.look += 1;
        let look = self.permissions_page.look;
        let found = cx.background_executor().spawn(async move {
            let find = |(name, root, names): (String, PathBuf, Names)| {
                let (files, _) = names.find(&root);
                let files = files.iter().map(|f| {
                    let inside = f.strip_prefix(&root).unwrap_or(f);
                    coris_project::brings::plain(&inside.to_string_lossy())
                });
                (name, files.collect())
            };
            folders.into_iter().map(find).collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                if this.permissions_page.look == look {
                    this.permissions_page.found = Some(found);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn raw_secret_files(&self, scope: &GeneralScope) -> Vec<Value> {
        match self.settings.layer_value(scope.scope(), SECRET_FILES) {
            Some(Value::Array(patterns)) => patterns.clone(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn add_secret_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.permissions_page.secret.clone() else {
            return;
        };
        let pattern = field.read(cx).value().trim().to_owned();
        if pattern.is_empty() {
            return;
        }
        let scope = self.general.scope.clone();
        let user = scope == GeneralScope::User;
        let problem = match secrets::problem(&pattern) {
            None if !user && pattern.starts_with('!') => {
                Some("only the user settings can take files out")
            }
            problem => problem,
        };
        if let Some(problem) = problem {
            let text = format!("{pattern}: {problem}");
            crate::toast::show(crate::toast::Toast::error(text), window, cx);
            return;
        }
        let mut patterns = self.raw_secret_files(&scope);
        if !patterns.iter().any(|p| *p == pattern) {
            patterns.push(pattern.into());
            self.write_general(SECRET_FILES, Value::Array(patterns), window, cx);
        }
        field.update(cx, |f, cx| f.set_value("", window, cx));
        self.find_secret_files(cx);
    }

    pub(crate) fn remove_secret_file(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut patterns = self.raw_secret_files(&self.general.scope.clone());
        if index >= patterns.len() {
            return;
        }
        patterns.remove(index);
        match patterns.is_empty() {
            true => self.reset_general(SECRET_FILES, window, cx),
            false => self.write_general(SECRET_FILES, Value::Array(patterns), window, cx),
        }
        self.find_secret_files(cx);
    }

    /// SECRET FILES: Coris's own patterns, those of each scope, a field to
    /// add one, and the files they mean.
    pub(crate) fn secret_files_section(
        &self,
        layers: &[ScopeLayer],
        values: &PermissionValues,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mono = Fonts::mono(cx);
        let row = |id: String, text: String, from: String| {
            div()
                .id(SharedString::from(id))
                .min_h(size(theme::PERM_RULE_ROW_HEIGHT))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(size(theme::SPACE_10))
                .py(size(theme::SPACE_6))
                .pl(size(theme::SPACE_12))
                .pr(size(theme::SPACE_10))
                .border_b_1()
                .border_color(color(theme::BORDER))
                .aria_label(text.clone())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(mono.clone())
                        .text_size(theme::code(theme::TEXT_SM))
                        .text_color(color(theme::FOREGROUND_BRIGHT))
                        .flex()
                        .flex_wrap()
                        .gap_x(size(theme::SPACE_12))
                        // A line breaks between patterns, not inside one.
                        .children(text.split("  ").map(|p| div().child(p.to_owned()))),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(theme::text(theme::TEXT_SM))
                        .text_color(color(theme::MUTED))
                        .child(from),
                )
        };
        let own: Vec<String> = Names::own().patterns().collect();
        let mut card = card()
            .id("perm-secrets")
            .child(row("perm-secrets-own".into(), own.join("  "), "Coris".into()).test_support());
        let mut n = 0;
        for layer in layers {
            let removable = layer.scope == self.general.scope;
            for (index, value) in self.raw_secret_files(&layer.scope).into_iter().enumerate() {
                let Some(pattern) = value.as_str().map(str::to_owned) else {
                    continue;
                };
                let setting = Setting::SecretFile(pattern.clone());
                let marked = removable.then(|| self.permissions_page.mark_of(&setting));
                let id = format!("perm-secret-{n}");
                n += 1;
                let from = crate::permissions_view::scope_name(&layer.scope, self);
                let remove = removable.then(|| {
                    div()
                        .id(SharedString::from(format!("{id}-remove")))
                        .role(Role::Button)
                        .tab_index(0)
                        .w(size(theme::PERM_REMOVE_WIDTH))
                        .flex_shrink_0()
                        .flex()
                        .justify_center()
                        .text_size(theme::text(theme::PERM_REMOVE_SIZE))
                        .text_color(color(theme::MUTED))
                        .cursor_pointer()
                        .aria_label(format!("Remove {pattern}"))
                        .tooltip(|window, cx| Tooltip::new("Remove").build(window, cx))
                        .child("\u{d7}")
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.remove_secret_file(index, window, cx)
                        }))
                        .test_support()
                });
                let row = row(id, pattern, from).relative().children(marked.flatten());
                card = card.child(row.children(remove).test_support());
            }
        }
        let field = div()
            .id("perm-secret-pattern")
            .flex_1()
            .min_w_0()
            .h(theme::room(theme::PERM_PATTERN_HEIGHT, theme::TEXT_BASE))
            .flex()
            .items_center()
            .px(size(theme::SPACE_8))
            .rounded(size(theme::PERM_PATTERN_RADIUS))
            .bg(color(theme::SUNKEN))
            .border_1()
            .border_color(color(theme::BORDER))
            .font_family(mono)
            .children(
                (self.permissions_page.secret.as_ref())
                    .map(|state| Input::new(state).appearance(false).px_0()),
            )
            .test_support();
        let add = chip()
            .id("perm-secret-add")
            .role(Role::Button)
            .tab_index(0)
            .flex_shrink_0()
            .cursor_pointer()
            .child("+ Add")
            .on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.add_secret_file(window, cx)),
            )
            .test_support();
        let card = card.child(
            div()
                .h(size(theme::PERM_ADD_ROW_HEIGHT))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(size(theme::SPACE_8))
                .px(size(theme::SPACE_12))
                .child(field)
                .child(add),
        );
        let note = |id: &'static str, text: String| {
            div()
                .id(id)
                .text_size(theme::text(theme::TEXT_SM))
                .text_color(color(theme::MUTED))
                .aria_label(text.clone())
                .child(text)
                .test_support()
        };
        let agents = match values.level(Action::ReadSecrets) {
            Level::Deny => "Agents cannot open these.",
            _ => "Agents ask before they open these.",
        };
        let on = values.sandbox && coris_agent::sandbox::has_one("claude-code");
        let commands = match on {
            true => "Commands in the sandbox cannot read them.",
            false => "Commands can read them: turn on Sandbox to keep them out.",
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(size(theme::GENERAL_CAPTION_GAP))
            .child(card.test_support())
            .children(
                (self.permissions_page.found.as_deref())
                    .map(|found| note("perm-secrets-found", found_text(found))),
            )
            .child(
                note("perm-secrets-note", format!("{agents} {commands}"))
                    .when(!on, |n| n.text_color(color(theme::WARNING))),
            );
        section("SECRET FILES", body).into_any_element()
    }
}

/// "In shop: .env, api/.env.local"
fn found_text(found: &[(String, Vec<String>)]) -> String {
    let lines = found.iter().filter(|(_, files)| !files.is_empty());
    let lines: Vec<String> = lines
        .map(|(folder, files)| {
            let shown = files.len().min(MAX_FOUND);
            let more = match files.len() - shown {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            format!("In {folder}: {}{more}", files[..shown].join(", "))
        })
        .collect();
    match lines.is_empty() {
        true => "None in the open folders".to_owned(),
        false => lines.join(". "),
    }
}
