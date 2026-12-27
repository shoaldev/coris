//! "Deny Such Commands…" of an entry (`094` US2): a Deny rule with the
//! suggested pattern, written only after the yes.

use std::cell::Cell;
use std::rc::Rc;

use coris_agent::decisions::{By, Entry, Scope, Setting};
use coris_agent::permissions::{Rule, RuleKind};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, ClickEvent, Context, InteractiveElement as _, IntoElement as _,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div,
};
use serde_json::{Value, json};

use crate::Shell;
use crate::dialog::{self, Frame, Level};
use crate::git_settings_view::caption;
use crate::icons::{Codicon, codicon};
use crate::theme::{self, color, size};
use crate::toast::{self, Toast};
use crate::widgets::Fonts;

const TEXT: &str = "From the next request on, in every session the scope covers. What was done \
                    stays done.";

impl Shell {
    /// Where the rule can be written, with their names, and which of them it
    /// starts with: that of the rule or action that let the command through,
    /// else the folder.
    fn deny_scopes(&self, entry: &Entry) -> (Vec<(Scope, String)>, usize) {
        let mut scopes = vec![(Scope::User, "User".to_owned())];
        if self
            .settings
            .file(coris_settings::Scope::Workspace)
            .is_some()
        {
            scopes.push((Scope::Workspace, "Workspace".into()));
        }
        let folder = entry.folder.clone().map(Scope::Folder);
        if let Some(folder) = folder.filter(|f| self.settings_scope(f).is_some())
            && let Scope::Folder(root) = &folder
        {
            let name = self.decision_folder(root);
            scopes.push((folder, name));
        }
        let decided = match &entry.by {
            By::Rules(rules) => rules.first().map(|(_, scope)| scope),
            By::Action(_, scope) => Some(scope),
            _ => None,
        };
        let same = decided.and_then(|d| scopes.iter().position(|(s, _)| s == d));
        let last = scopes.len() - 1;
        (scopes, same.unwrap_or(last))
    }

    pub(super) fn ask_to_deny(
        &mut self,
        entry: &Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pattern) = entry.deny_pattern() else {
            return;
        };
        let field = cx.new(|cx| InputState::new(window, cx).default_value(pattern));
        let typing = Rc::new(
            window.subscribe(&field, cx, |_, event: &InputEvent, window, _| {
                if matches!(event, InputEvent::Change) {
                    window.refresh();
                }
            }),
        );
        let (scopes, first) = self.deny_scopes(entry);
        let (scopes, chosen) = (Rc::new(scopes), Rc::new(Cell::new(first)));
        let shell = cx.entity().downgrade();
        let entry = entry.clone();
        let [cancel, confirm] = dialog::handles(cx);
        let add = {
            let (field, scopes, chosen) = (field.clone(), scopes.clone(), chosen.clone());
            Rc::new(move |window: &mut Window, cx: &mut gpui_kit::App| {
                let pattern = field.read(cx).value().trim().to_owned();
                if pattern.is_empty() {
                    return;
                }
                let scope = scopes[chosen.get()].0.clone();
                dialog::close(window, cx);
                shell
                    .update(cx, |this, cx| {
                        this.add_deny_rule(pattern, scope, window, cx)
                    })
                    .ok();
            })
        };
        let field_focus = gpui_kit::Focusable::focus_handle(field.read(cx), cx);
        dialog::open(&field_focus, window, cx, move |dialog, window, cx| {
            let _keep = typing.clone();
            let pattern = field.read(cx).value().trim().to_owned();
            let misses = !pattern.is_empty() && !entry.denied_by(&pattern);
            let command = SharedString::from(coris_project::brings::plain(&entry.what));
            let note = |text: gpui_kit::AnyElement| {
                div()
                    .flex()
                    .items_center()
                    .text_size(theme::text(theme::TEXT_SM))
                    .text_color(color(theme::MUTED))
                    .child(text)
            };
            let segments = scopes.iter().enumerate().map(|(ix, (_, name))| {
                let on = chosen.get() == ix;
                let chosen = chosen.clone();
                div()
                    .id(SharedString::from(format!("deny-scope-{ix}")))
                    .role(gpui_kit::Role::RadioButton)
                    .tab_index(0)
                    .h(theme::room(theme::GENERAL_SEGMENT_HEIGHT, theme::TEXT_SM))
                    .px(size(theme::SPACE_10))
                    .flex()
                    .items_center()
                    .text_size(theme::text(theme::TEXT_SM))
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .when(ix > 0, |s| {
                        s.border_l_1().border_color(color(theme::BORDER_STRONG))
                    })
                    .when(on, |s| s.bg(color(theme::SELECTED)))
                    .text_color(color(match on {
                        true => theme::FOREGROUND_BRIGHT,
                        false => theme::MUTED,
                    }))
                    .aria_label(name.clone())
                    .aria_selected(on)
                    .child(name.clone())
                    .on_click(move |_: &ClickEvent, window, _| {
                        chosen.set(ix);
                        window.refresh();
                    })
                    .test_support()
            });
            let body = div()
                .flex()
                .flex_col()
                .gap(size(theme::SPACE_10))
                .child(TEXT)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(size(theme::SPACE_6))
                        .child(caption("PATTERN"))
                        .child(
                            div()
                                .id("deny-pattern")
                                .h(size(theme::DIALOG_INPUT_HEIGHT))
                                .font_family(Fonts::mono(cx))
                                .child(Input::new(&field))
                                .test_support(),
                        )
                        .child(note(
                            dialog::named_text("", &["*".into()], "stands for anything.", cx)
                                .into_any_element(),
                        )),
                )
                .children(misses.then(|| {
                    div()
                        .id("deny-misses")
                        .aria_label(format!("This pattern does not match {command}."))
                        .flex()
                        .gap(size(theme::SPACE_8))
                        .text_size(theme::text(theme::TEXT_SM))
                        .child(div().pt(size(theme::SPACE_2)).child(codicon(
                            Codicon::Warning,
                            theme::ICON_SIZE_SMALL,
                            theme::WARNING,
                        )))
                        .child(div().flex_1().min_w_0().child(dialog::named_text(
                            "This pattern does not match ",
                            std::slice::from_ref(&command),
                            ".",
                            cx,
                        )))
                        .test_support()
                }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(size(theme::SPACE_6))
                        .child(caption("WRITTEN IN"))
                        .child(
                            div()
                                .flex()
                                .rounded(size(theme::RADIUS_BUTTON))
                                .border_1()
                                .border_color(color(theme::BORDER_STRONG))
                                .overflow_hidden()
                                .children(segments),
                        ),
                );
            let (click, enter) = (add.clone(), add.clone());
            let empty = pattern.is_empty();
            let footer = vec![
                (
                    cancel.clone(),
                    dialog::button("dialog-cancel", "Cancel".into(), theme::ELEVATED)
                        .text_color(color(theme::FOREGROUND_BRIGHT))
                        .border_color(color(theme::BORDER_STRONG))
                        .on_click(|_: &ClickEvent, window, cx| dialog::close(window, cx)),
                ),
                (
                    confirm.clone(),
                    dialog::button("dialog-confirm", "Add Deny Rule".into(), theme::PRIMARY)
                        .when(empty, |b| b.opacity(theme::DIALOG_DISABLED_OPACITY))
                        .on_click(move |_: &ClickEvent, window, cx| click(window, cx)),
                ),
            ];
            dialog::frame(
                dialog,
                Frame {
                    width: theme::DIALOG_WIDTH,
                    level: Level::Confirm,
                    title: "Deny such commands?".into(),
                    body: body.into_any_element(),
                    footer_left: None,
                    footer,
                },
                window,
            )
            .on_ok(move |_, window, cx| {
                enter(window, cx);
                false
            })
        });
    }

    fn add_deny_rule(
        &mut self,
        pattern: String,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(place) = self.settings_scope(&scope) else {
            return;
        };
        let mut rules = self.raw_rules(place.scope());
        let there = rules.iter().any(|r| {
            serde_json::from_value::<Rule>(r.clone()).is_ok_and(|r| {
                r.kind == RuleKind::Deny && r.pattern.trim() == pattern && r.folder.is_none()
            })
        });
        if !there {
            rules.push(json!({ "kind": "deny", "pattern": pattern }));
            let written = self.write_as_allowed(&place, |this| {
                (this.settings).write(place.scope(), "permissions.rules", Value::Array(rules))
            });
            let failed = written.is_err();
            self.after_general_write(written, window, cx);
            if failed {
                return;
            }
        }
        let name = match &scope {
            Scope::Folder(root) => self.decision_folder(root),
            scope => scope.label(),
        };
        let shell = cx.entity().downgrade();
        let setting = Setting::Rule(RuleKind::Deny, pattern.clone());
        let show: toast::Handler = Rc::new(move |window, cx| {
            shell
                .update(cx, |this, cx| {
                    this.show_permission(&setting, &scope, window, cx)
                })
                .ok();
        });
        let done = match there {
            true => "is already there",
            false => "added",
        };
        let toast = Toast::done(format!("Deny rule `{pattern}` {done} \u{b7} {name}"));
        toast::show(toast.action("Show Rule", show), window, cx);
    }
}
