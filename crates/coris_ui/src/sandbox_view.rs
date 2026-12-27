//! What a session shows of its sandbox (`092`): the mark before the mode and
//! its popover, the bar while it cannot start, the questions before it goes
//! off, and the words of the requests and commands it is about
//! (`contracts/ui.md`).

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use coris_agent::permissions::Level;
use coris_agent::sandbox::{self, Reach, Sandbox, Stopped, Wanted};
use coris_agent::{
    Entry, PermissionKind, PermissionRequest, PermissionState, SessionId, SessionInfo, ToolCall,
    ToolStatus,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, FontWeight, HighlightStyle,
    InteractiveElement as _, IntoElement as _, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, TestSupportExt as _, WeakEntity,
    Window, deferred, div,
};

use crate::Shell;
use crate::agent_sessions::sandbox::Facts;
use crate::agent_sessions::{AgentSessions, CODEX, SessionView};
use crate::chat::{eid, link};
use crate::composer::{self, ComposerMenu};
use crate::dialog::{self, Destructive};
use crate::icons::{Codicon, codicon};
use crate::settings_view::{SettingsSection, short_path};
use crate::theme::{self, color, size};
use crate::widgets::Fonts;

/// The popover names no more folders than this.
const MAX_FOLDERS: usize = 3;

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// "Sandbox", and in which color.
fn mark_words(state: &Sandbox) -> Option<(&'static str, u32)> {
    Some(match state {
        Sandbox::NotAsked => return None,
        Sandbox::On => ("Sandbox", theme::FOREGROUND_BRIGHT),
        Sandbox::Own => ("Codex's sandbox", theme::MUTED),
        Sandbox::Off => ("Sandbox off", theme::WARNING),
        Sandbox::Missing(_) => ("Sandbox failed", theme::DANGER),
        Sandbox::Absent => ("No sandbox", theme::SUBTLE),
    })
}

/// What a screen reader says of it.
fn mark_label(state: &Sandbox, agent: &str) -> String {
    match state {
        Sandbox::On => {
            format!("Sandbox on, {agent}. Commands write only in this session's folders")
        }
        Sandbox::Off => "Sandbox off. Commands can change any of your files".into(),
        Sandbox::Missing(what) => format!("Sandbox failed: {what}"),
        Sandbox::Absent => format!("No sandbox, {agent}"),
        Sandbox::Own | Sandbox::NotAsked => "Codex's sandbox".into(),
    }
}

/// The mark before the mode; `narrow` leaves only its icon.
pub(crate) fn mark(
    agents: &AgentSessions,
    info: &SessionInfo,
    open: bool,
    narrow: bool,
    cx: &Context<Shell>,
) -> Option<AnyElement> {
    let state = agents.sandbox(&info.id);
    let (text, token) = mark_words(&state)?;
    let toggle = info.id.clone();
    let icon = match state {
        Sandbox::On => theme::MUTED,
        _ => token,
    };
    let button = composer::control()
        .id("composer-sandbox")
        .flex_shrink_0()
        .cursor_pointer()
        .tab_index(0)
        .role(Role::Button)
        .aria_label(mark_label(&state, &info.agent_name))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .focus_visible(|c| c.border_color(color(theme::PRIMARY)))
        .when(open, |c| c.bg(color(theme::ELEVATED)))
        .hover(|c| c.bg(color(theme::ELEVATED)))
        .text_color(color(token))
        .child(codicon(
            Codicon::TerminalSecure,
            theme::ICON_SIZE_SMALL,
            icon,
        ))
        .when(!narrow, |c| {
            c.child(div().id("composer-sandbox-text").child(text).test_support())
        })
        // Not the backdrop's: a second press closes the popover.
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation()
        })
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.toggle_composer_menu(&toggle, ComposerMenu::Sandbox, cx)
        }))
        .test_support();
    let facts = open.then(|| agents.sandbox_facts(&info.id)).flatten();
    let popover = facts.map(|facts| popover(&state, &facts, info, cx));
    let mark = div().relative().child(button).children(popover);
    Some(mark.into_any_element())
}

/// A line of the popover: its icon and the words.
fn line(
    id: &'static str,
    icon: Codicon,
    token: u32,
    text: StyledText,
    label: String,
) -> AnyElement {
    div()
        .id(id)
        .aria_label(label)
        .flex()
        .items_start()
        .gap(size(theme::SPACE_8))
        .child(
            codicon(icon, theme::ICON_SIZE_SMALL, token)
                .flex_shrink_0()
                .mt(size(theme::SPACE_2)),
        )
        .child(div().flex_1().min_w_0().child(text))
        .test_support()
        .into_any_element()
}

fn note(id: &'static str, text: String) -> AnyElement {
    let shown = StyledText::new(text.clone());
    line(id, Codicon::Info, theme::MUTED, shown, text)
}

/// `text` with its first `bright` bytes standing out.
fn led(text: &str, bright: usize) -> StyledText {
    let style = HighlightStyle::color(color(theme::FOREGROUND_BRIGHT).into());
    StyledText::new(text.to_owned()).with_highlights([(0..bright, style)])
}

/// Where its commands write, what they reach and what they read.
fn limits(state: &Sandbox, facts: &Facts, info: &SessionInfo, cx: &App) -> Vec<AnyElement> {
    let codex = info.agent_id == CODEX;
    let own = facts.wish.wanted == Wanted::Own;
    let reads_only = codex && info.modes.current.as_deref() == Some("read-only");
    let names: Vec<SharedString> = match facts.folders.len() {
        0..=MAX_FOLDERS => {
            let mut names: Vec<_> = facts.folders.iter().map(|f| short_path(f)).collect();
            for name in names.iter_mut().rev().skip(1) {
                name.push(',');
            }
            names.into_iter().map(Into::into).collect()
        }
        n => vec![format!("{n} folders").into()],
    };
    let after = match own {
        true => ", a temporary folder and where your Claude Code settings let it",
        false => " and a temporary folder",
    };
    let (writes, spoken) = match reads_only {
        true => {
            let text = "Writes nothing in this mode";
            (led(text, "Writes".len()), text.to_owned())
        }
        false => (
            dialog::led_text("Writes", " only in ", &names, after, cx),
            format!("Writes only in {}{after}", names.join(" ")),
        ),
    };
    let (reaches, open) = match facts.wish.network {
        _ if own => (
            "Reaches the addresses your Claude Code settings allow",
            false,
        ),
        Level::Allow => ("Reaches any address", true),
        Level::Ask if !codex => (
            "Reaches this computer, and an address once you allow it",
            false,
        ),
        _ => ("Reaches this computer only", false),
    };
    let reads = "Can read most of your files, but not your keys for SSH and cloud tools";
    let secrets = match facts.wish.secrets.is_secret(Path::new(".env"), &[]) {
        true => "Cannot read secret files, such as .env",
        false => "Cannot read secret files",
    };
    debug_assert_eq!(*state, Sandbox::On);
    vec![
        line(
            "sandbox-writes",
            Codicon::File,
            theme::MUTED,
            writes,
            spoken,
        ),
        line(
            "sandbox-reaches",
            Codicon::Globe,
            if open { theme::WARNING } else { theme::MUTED },
            led(reaches, "Reaches".len()),
            reaches.into(),
        ),
        line(
            "sandbox-reads",
            Codicon::Warning,
            theme::WARNING,
            led(reads, "Can read".len()),
            reads.into(),
        ),
        line(
            "sandbox-secrets",
            Codicon::Lock,
            theme::MUTED,
            led(secrets, "Cannot read".len()),
            secrets.into(),
        ),
    ]
}

/// The secret files the user opened to the commands of this session.
fn opened_files(info: &SessionInfo, files: &[PathBuf], cx: &Context<Shell>) -> Vec<AnyElement> {
    let row = |(n, file): (usize, &PathBuf)| {
        let text = format!("Can read {}", crate::secrets_view::name_of(file));
        let (id, file) = (info.id.clone(), file.clone());
        let close = link(eid("sandbox-close-file", n), "Close Again")
            .role(Role::Button)
            .tab_index(0)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.agents
                    .update(cx, |a, cx| a.close_to_commands(&id, &file, cx))
            }))
            .test_support();
        div()
            .id(eid("sandbox-opened-file", n))
            .aria_label(text.clone())
            .flex()
            .items_center()
            .gap(size(theme::SPACE_8))
            .child(codicon(
                Codicon::Warning,
                theme::ICON_SIZE_SMALL,
                theme::WARNING,
            ))
            .child(div().flex_1().min_w_0().child(text))
            .child(close)
            .test_support()
            .into_any_element()
    };
    files.iter().enumerate().map(row).collect()
}

/// What does not hold as one would think, each only where it is true.
fn notes(state: &Sandbox, facts: &Facts, info: &SessionInfo) -> Vec<AnyElement> {
    let codex = info.agent_id == CODEX;
    let mode = info.modes.current_choice();
    let mut notes = Vec::new();
    if *state == Sandbox::On {
        if !facts.wish.excluded.is_empty() {
            let commands: Vec<_> = facts.wish.excluded.iter().map(|c| shown(c)).collect();
            notes.push(note(
                "sandbox-note-excluded",
                format!(
                    "Your Claude Code settings run these outside: {}.",
                    commands.join(", ")
                ),
            ));
        }
        if !codex && facts.wish.network == Level::Ask && mode.is_some_and(|m| m.skips_permissions) {
            let text = "In this mode addresses are not asked about.";
            notes.push(note("sandbox-note-addresses", text.into()));
        }
        if facts.wish.locked {
            let text = "This folder's own sandbox settings are not used. No command here can \
                        ask to run outside.";
            notes.push(note("sandbox-note-locked", text.into()));
        }
        if codex {
            let text = match facts.wish.network {
                Level::Allow => "Commits ask to run outside.",
                _ => {
                    "Codex asks for the network as a whole, not for an address. Commits ask to \
                     run outside."
                }
            };
            notes.push(note("sandbox-note-codex", text.into()));
        }
    }
    if facts.rules && matches!(state, Sandbox::On | Sandbox::Own) {
        let text = "Codex has rules of yours that run commands outside without asking.";
        notes.push(note("sandbox-note-rules", text.into()));
    }
    if facts.changes {
        let text = "Holds from your next message on.";
        notes.push(note("sandbox-note-next", text.into()));
    }
    notes
}

fn button(id: &'static str, label: &'static str, on_click: Click) -> AnyElement {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .h(size(theme::CONTROL_HEIGHT))
        .px(size(theme::SPACE_10))
        .flex()
        .flex_shrink_0()
        .items_center()
        .whitespace_nowrap()
        .rounded(size(theme::RADIUS_BUTTON))
        .border_1()
        .border_color(color(theme::BORDER_STRONG))
        .bg(color(theme::ELEVATED))
        .focus_visible(|b| b.border_color(color(theme::PRIMARY)))
        .hover(|b| b.bg(color(theme::BORDER_STRONG)))
        .cursor_pointer()
        .text_size(theme::text(theme::TEXT_SM))
        .text_color(color(theme::FOREGROUND_BRIGHT))
        .child(label)
        .on_click(on_click)
        .test_support()
        .into_any_element()
}

/// "Turn Off for This Session…", which asks.
fn turn_off(id: &'static str, session: &SessionId, cx: &Context<Shell>) -> AnyElement {
    let session = session.clone();
    let click = cx.listener(move |this, _: &ClickEvent, window, cx| {
        this.ask_sandbox_off(&session, window, cx)
    });
    button(id, "Turn Off for This Session\u{2026}", Box::new(click))
}

fn popover(state: &Sandbox, facts: &Facts, info: &SessionInfo, cx: &Context<Shell>) -> AnyElement {
    let agent = &info.agent_name;
    let codex = info.agent_id == CODEX;
    let says = |text: String| {
        div()
            .id("sandbox-says")
            .aria_label(text.clone())
            .child(text)
            .test_support()
            .into_any_element()
    };
    let title = match state {
        Sandbox::On if codex => "Codex's sandbox, set by Coris".to_owned(),
        Sandbox::On => format!("{agent}'s sandbox"),
        Sandbox::Own | Sandbox::NotAsked => "Codex's sandbox".to_owned(),
        Sandbox::Off => "Sandbox off".to_owned(),
        Sandbox::Missing(_) => "Sandbox failed".to_owned(),
        Sandbox::Absent if cfg!(unix) => "No sandbox for this agent".to_owned(),
        Sandbox::Absent => "No sandbox on this system".to_owned(),
    };
    let anywhere = "Commands of this session can change any of your files and reach any address.";
    let lets_out = (info.modes.current.as_deref())
        .is_some_and(|mode| sandbox::mode_lets_out(&info.agent_id, mode));
    let mut body = match state {
        Sandbox::On => limits(state, facts, info, cx),
        Sandbox::Own | Sandbox::NotAsked if lets_out => {
            vec![says("Codex can let commands out of it by itself.".into())]
        }
        Sandbox::Own | Sandbox::NotAsked => vec![says("Codex runs it by its own rules.".into())],
        Sandbox::Off => vec![says(format!(
            "{anywhere} Other sessions keep their sandbox."
        ))],
        Sandbox::Missing(what) => vec![says(format!("The sandbox cannot start: {what}."))],
        Sandbox::Absent => vec![says(anywhere.into())],
    };
    if *state == Sandbox::On {
        body.extend(opened_files(info, &facts.opened, cx));
    }
    let notes = notes(state, facts, info);
    let outside = (*state == Sandbox::On).then(|| {
        let text = format!(
            "Not in the sandbox: files {agent} opens with its own tools, hooks and MCP servers."
        );
        div()
            .id("sandbox-not-in-it")
            .pt(size(theme::SPACE_8))
            .border_t_1()
            .border_color(color(theme::BORDER_STRONG))
            .text_size(theme::text(theme::TEXT_SM))
            .text_color(color(theme::MUTED))
            .aria_label(text.clone())
            .child(text)
            .test_support()
            .into_any_element()
    });
    body.extend(notes);
    body.extend(outside);

    let settings = link("sandbox-settings".into(), "Settings")
        .role(Role::Button)
        .tab_index(0)
        .on_click(cx.listener({
            let id = info.id.clone();
            move |this, _: &ClickEvent, _, cx| {
                this.close_composer_menu(&id, cx);
                this.open_settings(cx);
                this.settings_section = SettingsSection::Permissions;
                cx.notify();
            }
        }))
        .test_support();
    let turn_on = || {
        let id = info.id.clone();
        let click = cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.turn_sandbox_on(&id, window, cx)
        });
        button("sandbox-turn-on", "Turn On", Box::new(click))
    };
    let act = match state {
        _ if facts.off => Some(turn_on()),
        Sandbox::On if facts.wish.wanted == Wanted::On => {
            Some(turn_off("sandbox-turn-off", &info.id, cx))
        }
        Sandbox::Missing(_) => Some(turn_off("sandbox-turn-off", &info.id, cx)),
        Sandbox::Off => Some(turn_on()),
        _ => None,
    };
    deferred(
        composer::popup("sandbox-popover", theme::SANDBOX_POPOVER_WIDTH)
            .right_0()
            .py_0()
            .role(Role::Dialog)
            .aria_label(title.clone())
            // Not the backdrop's: it stays open under a click.
            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation()
            })
            .child(
                div()
                    .p(size(theme::SPACE_14))
                    .flex()
                    .flex_col()
                    .gap(size(theme::SPACE_8))
                    .child(
                        div()
                            .id("sandbox-title")
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(theme::FOREGROUND_BRIGHT))
                            .aria_label(title.clone())
                            .child(title)
                            .test_support(),
                    )
                    .children(body),
            )
            .child(
                div()
                    .px(size(theme::SPACE_14))
                    .py(size(theme::SPACE_8))
                    .flex()
                    .items_center()
                    .border_t_1()
                    .border_color(color(theme::BORDER_STRONG))
                    .child(settings)
                    .child(div().flex_1())
                    .children(act),
            )
            .test_support(),
    )
    .into_any_element()
}

/// As wide as the message box.
fn over_the_box(child: AnyElement) -> AnyElement {
    div()
        .w_full()
        .max_w(theme::chat_width())
        .px(size(theme::SPACE_24))
        .pb(size(theme::SPACE_8))
        .child(child)
        .into_any_element()
}

fn frame(id: &'static str, label: String) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .role(Role::Status)
        .aria_label(label)
        .flex()
        .py(size(theme::SPACE_7))
        .px(size(theme::SPACE_12))
        .border_1()
        .border_color(color(theme::BORDER_STRONG))
        .rounded(size(theme::RADIUS_CARD))
        .bg(color(theme::PANEL))
        .text_size(theme::text(theme::TEXT_SM))
        .text_color(color(theme::FOREGROUND))
}

/// What of the sandbox stands over the message box: why it cannot start with
/// the messages that wait, or that it goes off.
pub(crate) fn bars(
    agents: &AgentSessions,
    info: &SessionInfo,
    cx: &Context<Shell>,
) -> Vec<AnyElement> {
    let mut bars = Vec::new();
    if let Sandbox::Missing(what) = agents.sandbox(&info.id) {
        bars.push(over_the_box(missing_bar(&what, &info.id, cx)));
        let held = agents.session(&info.id).map_or(&[][..], SessionView::held);
        bars.extend(
            held.iter()
                .enumerate()
                .map(|(n, message)| over_the_box(waiting_message(n, message.text.clone()))),
        );
    }
    if agents.sandbox_goes_off(&info.id) {
        bars.push(over_the_box(goes_off_line(&info.id, cx)));
    }
    bars
}

fn missing_bar(what: &str, id: &SessionId, cx: &Context<Shell>) -> AnyElement {
    const LEAD: &str = "The sandbox cannot start:";
    let text = format!("{LEAD} {what}");
    let install = sandbox::install_line(what).map(|command| {
        let copied = command.clone();
        div()
            .flex()
            .items_center()
            .gap(size(theme::SPACE_8))
            .child(
                div()
                    .id("sandbox-install")
                    .flex_1()
                    .min_w_0()
                    .py(size(theme::SPACE_4))
                    .px(size(theme::SPACE_8))
                    .rounded(size(theme::RADIUS_ICON_BUTTON))
                    .bg(color(theme::SUNKEN))
                    .font_family(Fonts::mono(cx))
                    .text_size(theme::code(theme::TEXT_SM))
                    .text_color(color(theme::FOREGROUND_BRIGHT))
                    .aria_label(command.clone())
                    .child(command)
                    .test_support(),
            )
            .child(
                link("sandbox-copy".into(), "Copy")
                    .role(Role::Button)
                    .tab_index(0)
                    .on_click(move |_: &ClickEvent, _, cx: &mut App| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
                    })
                    .test_support(),
            )
    });
    let retry = cx.listener(|this, _: &ClickEvent, _, cx| {
        this.agents.update(cx, |a, cx| a.check_sandboxes(cx))
    });
    let buttons = div()
        .flex()
        .flex_wrap()
        .gap(size(theme::SPACE_8))
        .child(button("sandbox-retry", "Try Again", Box::new(retry)))
        .child(turn_off("sandbox-bar-off", id, cx));
    frame("sandbox-bar", text.clone())
        .items_start()
        .gap(size(theme::SPACE_8))
        .child(
            codicon(Codicon::Error, theme::ICON_SIZE_SMALL, theme::DANGER)
                .flex_shrink_0()
                .mt(size(theme::SPACE_2)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(size(theme::SPACE_6))
                .child(led(&text, LEAD.len()))
                .children(install)
                .child(buttons),
        )
        .test_support()
        .into_any_element()
}

/// A message of the user that goes out once the sandbox works, or is off.
fn waiting_message(n: usize, text: String) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_end()
        .gap(size(theme::SPACE_4))
        .child(
            div()
                .id(eid("sandbox-held", n))
                .max_w(gpui_kit::relative(theme::USER_BUBBLE_MAX_SHARE))
                .py(size(theme::SPACE_6))
                .px(size(theme::SPACE_10))
                .rounded(size(theme::RADIUS_INPUT))
                .bg(color(theme::SELECTED))
                .opacity(theme::OPACITY_SENDING)
                .aria_label(text.clone())
                .child(text)
                .test_support(),
        )
        .child(
            div()
                .text_size(theme::text(theme::TEXT_SM))
                .text_color(color(theme::MUTED))
                .child("Waiting for the sandbox"),
        )
        .into_any_element()
}

fn goes_off_line(id: &SessionId, cx: &Context<Shell>) -> AnyElement {
    const TEXT: &str = "Sandbox off from your next message on";
    let id = id.clone();
    frame("sandbox-goes-off", TEXT.into())
        .items_center()
        .gap(size(theme::SPACE_8))
        .child(codicon(Codicon::Info, theme::ICON_SIZE_SMALL, theme::MUTED))
        .child(div().flex_1().min_w_0().child(TEXT))
        .child(
            link("sandbox-undo".into(), "Undo")
                .role(Role::Button)
                .tab_index(0)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.agents
                        .update(cx, |a, cx| a.set_sandbox_off(&id, false, cx))
                }))
                .test_support(),
        )
        .test_support()
        .into_any_element()
}

/// Text of an agent as plain text in which nothing hides (`091`).
fn shown(text: &str) -> String {
    coris_project::brings::plain(text)
}

/// The words of a request that widens the sandbox (cards 4 to 6), or that
/// is to read a secret file (`093`).
#[derive(Clone)]
pub(crate) struct Ask {
    pub title: String,
    /// The label of the yes.
    pub allow: &'static str,
    /// Every address, when the title has only their number.
    pub hosts: Vec<String>,
    /// Why no button stands out, in the user's words.
    pub warns: Option<&'static str>,
    /// Beside the yes for this once there is one for the session (`093`).
    pub for_session: bool,
    /// "for this command", "3 commands are running".
    pub about: Option<String>,
    pub command: Option<String>,
    /// "Docker's socket is not reachable from the sandbox."
    pub says: Option<String>,
}

/// `running`: the commands of the session that run now.
pub(crate) fn ask(request: &PermissionRequest, running: &[String]) -> Option<Ask> {
    if !request.on_card_only() {
        return None;
    }
    if let [first, more @ ..] = &*request.secrets {
        let name = crate::secrets_view::name_of(first);
        let paths = request.secrets.iter().map(|p| shown(&p.to_string_lossy()));
        return Some(Ask {
            title: match more {
                [] => format!("Read the secret file {name}?"),
                _ => format!("Read {} secret files?", request.secrets.len()),
            },
            allow: "Allow once",
            warns: Some("Its contents then go to the agent and its provider."),
            for_session: true,
            about: None,
            command: Some(paths.collect::<Vec<_>>().join("\n")),
            says: None,
            hosts: Vec::new(),
        });
    }
    let hosts: Vec<String> = request.hosts.iter().map(|h| shown(h)).collect();
    // An address nobody can read is none to say yes to.
    let hides = (request.hosts.iter().zip(&hosts)).any(|(is, shown)| is != shown || is.is_empty());
    let hides = hides.then_some("This address has a character that cannot be seen.");
    let one = |lead: &str| match &*hosts {
        [one] if one.is_empty() => format!("{lead} an address without a name?"),
        [one] => format!("{lead} {one}?"),
        many => format!("{lead} {} addresses?", many.len()),
    };
    let ask = if request.reach == Reach::Leaves {
        Ask {
            title: "Run outside the sandbox?".into(),
            allow: "Allow once",
            warns: Some("It can then change any of your files and reach any address."),
            for_session: false,
            about: None,
            command: request.command.clone(),
            says: request.says.as_deref().map(shown),
            hosts: Vec::new(),
        }
    } else if request.kind == PermissionKind::Command {
        Ask {
            title: one("Run and connect to"),
            allow: "Allow once",
            warns: hides,
            for_session: false,
            about: None,
            command: request.command.clone(),
            says: None,
            hosts: if hosts.len() > 1 { hosts } else { Vec::new() },
        }
    } else {
        Ask {
            title: one("Connect to"),
            allow: "Allow for this session",
            warns: hides,
            for_session: false,
            about: match running {
                [] => None,
                [_] => Some("for this command".into()),
                many => Some(format!("{} commands are running", many.len())),
            },
            command: running.first().filter(|_| running.len() == 1).cloned(),
            says: None,
            hosts: if hosts.len() > 1 { hosts } else { Vec::new() },
        }
    };
    Some(ask)
}

/// "⟨U+200B⟩" stands for what cannot be seen: it stands out in red.
fn title_text(title: String) -> StyledText {
    let style = HighlightStyle::color(color(theme::DANGER).into());
    let marks: Vec<(Range<usize>, HighlightStyle)> = title
        .match_indices('\u{27e8}')
        .filter_map(|(at, _)| {
            let end = title[at..].find('\u{27e9}')?;
            Some((at..at + end + '\u{27e9}'.len_utf8(), style))
        })
        .collect();
    StyledText::new(title).with_highlights(marks)
}

fn code_block(id: gpui_kit::ElementId, text: String, mono: &SharedString) -> AnyElement {
    div()
        .id(id)
        .py(size(theme::SPACE_8))
        .px(size(theme::SPACE_10))
        .rounded(size(theme::RADIUS_BUTTON))
        .bg(color(theme::SUNKEN))
        .font_family(mono.clone())
        .text_size(theme::code(theme::TEXT_BASE))
        .aria_label(text.clone())
        .child(text)
        .test_support()
        .into_any_element()
}

/// The request over its buttons. An address wraps and is never cut: its end
/// says who owns it.
pub(crate) fn ask_body(ix: usize, ask: Ask, agent: &str, mono: &SharedString) -> AnyElement {
    let muted = |text: String| {
        div()
            .text_size(theme::text(theme::TEXT_SM))
            .text_color(color(theme::MUTED))
            .child(text)
    };
    div()
        .flex()
        .flex_col()
        .gap(size(theme::SPACE_10))
        .child(
            div()
                .id(eid("sandbox-ask", ix))
                .aria_label(ask.title.clone())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme::FOREGROUND_BRIGHT))
                .child(title_text(ask.title))
                .test_support(),
        )
        .children(ask.about.map(|about| {
            let text = format!("{agent} \u{b7} {about}");
            muted(text.clone())
                .id(eid("sandbox-ask-about", ix))
                .aria_label(text)
                .test_support()
        }))
        .children(
            ask.command
                .map(|c| code_block(eid("sandbox-ask-command", ix), c, mono)),
        )
        .when(!ask.hosts.is_empty(), |body| {
            body.child(
                div()
                    .id(eid("sandbox-ask-hosts", ix))
                    .max_h(size(theme::SANDBOX_HOSTS_HEIGHT))
                    .overflow_y_scroll()
                    .font_family(mono.clone())
                    .text_size(theme::code(theme::TEXT_SM))
                    .aria_label(ask.hosts.join(", "))
                    .children(ask.hosts.into_iter().map(|h| div().child(title_text(h))))
                    .test_support(),
            )
        })
        .children(ask.says.map(|says| {
            let text = format!("{agent} says: {says}");
            div()
                .id(eid("sandbox-ask-says", ix))
                .text_size(theme::text(theme::TEXT_SM))
                .aria_label(text.clone())
                .child(text)
                .test_support()
        }))
        .children(ask.warns.map(|warns| {
            div()
                .id(eid("sandbox-ask-warns", ix))
                .aria_label(warns)
                .flex()
                .items_start()
                .gap(size(theme::SPACE_8))
                .text_size(theme::text(theme::TEXT_SM))
                .child(
                    codicon(Codicon::Warning, theme::ICON_SIZE_SMALL, theme::WARNING)
                        .flex_shrink_0()
                        .mt(size(theme::SPACE_2)),
                )
                .child(div().flex_1().min_w_0().child(warns))
                .test_support()
        }))
        .into_any_element()
}

/// The commands of a session that run now, for the request about an address.
pub(crate) fn running_commands(session: &SessionView) -> Vec<String> {
    let entries = session.conversation.entries();
    let asks = |id: &str| {
        let mut requests = entries.iter().filter_map(Entry::pending_request);
        requests.any(|r| r.tool_call == id)
    };
    let calls = entries.iter().filter_map(|e| match e {
        Entry::Tool(call) if !call.status.is_finished() && !asks(&call.id) => call.command.clone(),
        _ => None,
    });
    calls.chain(session.tasks.running_names()).collect()
}

/// What a command's line in the chat says of the sandbox (card 7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CommandLine {
    Outside,
    Stopped(Stopped),
    /// The secret file it could not read, and whether the user can let it
    /// (`093` US2).
    CouldNotRead(PathBuf, bool),
}

pub(crate) fn command_line(
    agents: &AgentSessions,
    session: &SessionView,
    call: &ToolCall,
) -> Option<CommandLine> {
    call.command.as_ref()?;
    let left = session.conversation.entries().iter().any(|e| {
        matches!(e, Entry::Permission(p) if p.tool_call == call.id
            && p.reach == Reach::Leaves
            && matches!(p.state, PermissionState::Decided { kind, .. } if kind.allows()))
    });
    if left {
        return Some(CommandLine::Outside);
    }
    if call.status != ToolStatus::Failed {
        return None;
    }
    if let Some(file) = agents.could_not_read(&session.info.id, &call.output) {
        // Codex would open it to all of its sessions: it asks by itself to
        // run outside (`093` R4).
        let can = session.info.agent_id != CODEX;
        return Some(CommandLine::CouldNotRead(file, can));
    }
    let stopped = sandbox::stopped(&call.output)?;
    let on = || matches!(agents.sandbox(&session.info.id), Sandbox::On | Sandbox::Own);
    (stopped.sure || on()).then_some(CommandLine::Stopped(stopped))
}

/// "Outside the sandbox", at the right of its row.
pub(crate) fn outside(ix: usize) -> AnyElement {
    const TEXT: &str = "Outside the sandbox";
    div()
        .id(eid("tool-outside", ix))
        .flex_shrink_0()
        .text_size(theme::text(theme::TEXT_SM))
        .text_color(color(theme::WARNING))
        .aria_label(TEXT)
        .child(TEXT)
        .test_support()
        .into_any_element()
}

/// "Stopped by the sandbox: example.com", under its row.
pub(crate) fn stopped_line(ix: usize, stopped: &Stopped) -> AnyElement {
    let (text, token) = match stopped {
        Stopped { sure: false, .. } => ("Probably stopped by the sandbox".into(), theme::MUTED),
        Stopped { host: None, .. } => ("Stopped by the sandbox".into(), theme::WARNING),
        Stopped {
            host: Some(host), ..
        } => (
            format!("Stopped by the sandbox: {}", shown(host)),
            theme::WARNING,
        ),
    };
    div()
        .id(eid("tool-stopped", ix))
        .role(Role::Status)
        .aria_label(text.clone())
        // Under the word "Run" of the row above.
        .ml(size(theme::SPACE_6 + theme::SPACE_12 + theme::SPACE_8))
        .pb(size(theme::SPACE_4))
        .flex()
        .items_start()
        .gap(size(theme::SPACE_6))
        .text_size(theme::text(theme::TEXT_SM))
        .text_color(color(token))
        .child(
            codicon(Codicon::TerminalSecure, theme::ICON_SIZE_SMALL, token)
                .flex_shrink_0()
                .mt(size(theme::SPACE_2)),
        )
        .child(div().flex_1().min_w_0().child(text))
        .test_support()
        .into_any_element()
}

/// "Could not read .env", with the way to let it.
pub(crate) fn could_not_read_line(
    ix: usize,
    file: &Path,
    can: bool,
    shell: &WeakEntity<Shell>,
    id: &SessionId,
) -> AnyElement {
    const LET: &str = "Let Commands Read It\u{2026}";
    let text = format!("Could not read {}", crate::secrets_view::name_of(file));
    let (shell, id, file) = (shell.clone(), id.clone(), file.to_path_buf());
    let open = link(eid("tool-let-read", ix), LET)
        .role(Role::Button)
        .tab_index(0)
        .on_click(move |_: &ClickEvent, window, cx: &mut App| {
            let ask = |this: &mut Shell, cx: &mut Context<Shell>| {
                this.ask_open_to_commands(&id, file.clone(), window, cx)
            };
            shell.update(cx, ask).ok();
        })
        .test_support();
    div()
        .id(eid("tool-could-not-read", ix))
        .role(Role::Status)
        .aria_label(text.clone())
        .ml(size(theme::SPACE_6 + theme::SPACE_12 + theme::SPACE_8))
        .pb(size(theme::SPACE_4))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(size(theme::SPACE_6))
        .text_size(theme::text(theme::TEXT_SM))
        .text_color(color(theme::WARNING))
        .child(codicon(
            Codicon::TerminalSecure,
            theme::ICON_SIZE_SMALL,
            theme::WARNING,
        ))
        .child(text)
        .when(can, |line| line.child(open))
        .test_support()
        .into_any_element()
}

impl Shell {
    /// Asks once and says what it means; `Cancel` is the default.
    pub(crate) fn ask_sandbox_off(
        &mut self,
        id: &SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_composer_menu(id, cx);
        let Some(session) = self.agents.read(cx).session(id) else {
            return;
        };
        let anything = "Commands can then change any of your files and reach any address.";
        let consequence = match sandbox::mode_without(&session.info.agent_id) {
            Some(_) => format!("{anything} Codex then runs every command without asking."),
            None => format!("{anything} Your permissions still ask."),
        };
        let (shell, id) = (cx.entity().downgrade(), id.clone());
        dialog::destructive(
            Destructive {
                title: "Turn the sandbox off for this session?".into(),
                names: Vec::new(),
                consequence: consequence.into(),
                confirm: "Turn Off".into(),
                on_confirm: Rc::new(move |_, cx| {
                    shell
                        .update(cx, |this, cx| {
                            this.agents
                                .update(cx, |a, cx| a.set_sandbox_off(&id, true, cx))
                        })
                        .ok();
                }),
                typed: None,
            },
            window,
            cx,
        );
    }

    /// Nothing is asked: it only holds commands back.
    pub(crate) fn turn_sandbox_on(
        &mut self,
        id: &SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_composer_menu(id, cx);
        if self.agents.read(cx).sandbox_is_off(id) {
            self.agents
                .update(cx, |a, cx| a.set_sandbox_off(id, false, cx));
        } else {
            // A mode without one, which the agent took by itself.
            self.pick_mode(id, sandbox::CODEX_ASKS, window, cx);
        }
    }

    /// The questions before a mode of the agent that lets commands out, and
    /// what a mode means for a sandbox that is off. False when the mode has
    /// nothing to do with it.
    pub(crate) fn sandbox_before_mode(
        &mut self,
        id: &SessionId,
        mode: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let agents = self.agents.read(cx);
        let Some(session) = agents.session(id) else {
            return false;
        };
        let agent = session.info.agent_id.clone();
        let same = session.info.modes.current.as_deref() == Some(mode);
        let Some(without) = sandbox::mode_without(&agent) else {
            return false;
        };
        if !agents.sandbox_wanted(id) || same {
            return false;
        }
        let off = agents.sandbox_is_off(id);
        if mode == without {
            if !off {
                self.ask_sandbox_off(id, window, cx);
            }
            return !off;
        }
        if !sandbox::mode_lets_out(&agent, mode) {
            if off {
                self.mode_with_sandbox(id, mode, cx);
            }
            return off;
        }
        let (shell, id, mode) = (cx.entity().downgrade(), id.clone(), mode.to_owned());
        dialog::warning(
            "Let Codex decide what leaves the sandbox?".into(),
            Vec::new(),
            "In this mode Codex runs commands outside without asking you.".into(),
            "Use Auto Review",
            Rc::new(move |_, cx| {
                shell
                    .update(cx, |this, cx| this.mode_with_sandbox(&id, &mode, cx))
                    .ok();
            }),
            window,
            cx,
        );
        true
    }

    fn mode_with_sandbox(&mut self, id: &SessionId, mode: &str, cx: &mut Context<Self>) {
        self.agents.update(cx, |a, cx| {
            if a.sandbox_is_off(id) {
                a.set_sandbox_off(id, false, cx);
            }
            a.set_mode(id, mode, cx);
        });
    }

    /// Whether the palette can turn it on, or off, for the session in front.
    pub(crate) fn sandbox_turns(&self, on: bool, cx: &App) -> Result<(), &'static str> {
        let agents = self.agents.read(cx);
        let id = agents.selected_id().ok_or("no session is open")?;
        match agents.sandbox(id) {
            _ if !agents.sandbox_wanted(id) => Err("the sandbox is off in Settings"),
            Sandbox::Absent => Err("this agent has no sandbox"),
            _ if agents.sandbox_is_off(id) == on => Ok(()),
            _ if on => Err("the sandbox is on"),
            _ => Err("the sandbox is off for this session"),
        }
    }
}
