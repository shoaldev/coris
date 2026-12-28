//! The tab "Decisions" (`094`; `Decisions.dc.html`): which agent did what,
//! and who or which rule allowed it, across all sessions of the workspace.
//! What an entry is, how entries are found and folded live in
//! `coris_agent::decisions`, the log itself in `coris_workspace::decisions`;
//! [`log`] feeds it from the window.

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use coris_agent::decisions::{
    By, Decider, Entry, Filter, Kind, Lasts, Outcome, Place, Scope, Setting, fold, still_there,
};
use coris_agent::permissions::PermissionLayer;
use coris_agent::{SessionId, now_millis};
use coris_project::brings;
use coris_workspace::WorkspaceKey;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, ClipboardItem, Context, Entity, FocusHandle,
    FontWeight, InteractiveElement as _, IntoElement as _, KeyDownEvent, ListAlignment, ListOffset,
    ListState, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, Window, canvas, div, list, px,
};

use crate::chat::eid;
use crate::dialog::{self, Destructive};
use crate::general_view::{GeneralScope, arrow};
use crate::icons::{Codicon, codicon};
use crate::select_menu::{self, Choices, Opener, SelectEvent, SelectMenu};
use crate::theme::{self, color, size};
use crate::widgets::{Fonts, chip, dot};
use crate::{CenterTab, Shell};

mod deny;
pub(crate) mod log;
#[cfg(all(feature = "visual-test", target_os = "macos"))]
mod sample;
#[cfg(test)]
pub(crate) mod tests;

const NOT_IN_IT: &str = "Not in this list: reading and searching without a question, and what \
                         hooks, MCP servers and the scripts behind a command did. Kept for 90 days \
                         on this computer, or until their session is deleted.";

/// What the filters and the "⋯" of the tab open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    Time,
    Session,
    Folder,
    Agent,
    Kind,
    Outcome,
    Decider,
    More,
}

impl Menu {
    const FILTERS: [Menu; 7] = [
        Menu::Time,
        Menu::Session,
        Menu::Folder,
        Menu::Agent,
        Menu::Kind,
        Menu::Outcome,
        Menu::Decider,
    ];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Menu::Time => "decisions-time",
            Menu::Session => "decisions-session",
            Menu::Folder => "decisions-folder",
            Menu::Agent => "decisions-agent",
            Menu::Kind => "decisions-kind",
            Menu::Outcome => "decisions-outcome",
            Menu::Decider => "decisions-by",
            Menu::More => "decisions-more",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Menu::Time => "Any time",
            Menu::Session => "Session",
            Menu::Folder => "Folder",
            Menu::Agent => "Agent",
            Menu::Kind => "Kind",
            Menu::Outcome => "Outcome",
            Menu::Decider => "Decided by",
            Menu::More => "More",
        }
    }

    /// The choice that filters nothing.
    fn any(self) -> &'static str {
        match self {
            Menu::Time => "Any time",
            Menu::Session => "All sessions",
            Menu::Folder => "All folders",
            Menu::Agent => "All agents",
            Menu::Kind => "Any kind",
            Menu::Outcome => "Any outcome",
            Menu::Decider => "Anything",
            Menu::More => "",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Time {
    LastHour,
    Today,
    LastWeek,
}

impl Time {
    const ALL: [Time; 3] = [Time::LastHour, Time::Today, Time::LastWeek];

    fn label(self) -> &'static str {
        match self {
            Time::LastHour => "Last hour",
            Time::Today => "Today",
            Time::LastWeek => "Last 7 days",
        }
    }

    fn since(self, now: u64) -> u64 {
        const HOUR: u64 = 60 * 60 * 1000;
        match self {
            Time::LastHour => now.saturating_sub(HOUR),
            Time::Today => Days::default().start(now),
            Time::LastWeek => now.saturating_sub(7 * 24 * HOUR),
        }
    }
}

/// One choice of a menu; `None` filters nothing.
#[derive(Clone)]
enum Pick {
    Time(Option<Time>),
    Session(Option<String>),
    Folder(Option<PathBuf>),
    Agent(Option<String>),
    Kind(Option<Kind>),
    Outcome(Option<Outcome>),
    Decider(Option<Decider>),
    ClearLog,
}

/// What one line of the list shows.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Day(String),
    /// The entry at this place, and how many equal ones follow it.
    Entry(usize, usize),
    /// The gap at this place.
    Gap(usize),
}

/// The local day a time is in, without asking the time zone for each entry
/// of a day.
#[derive(Default)]
struct Days(Cell<Option<(u64, u64, i64)>>);

impl Days {
    fn of(&self, at: u64) -> (u64, u64, i64) {
        if let Some(day) = self.0.get()
            && (day.0..day.1).contains(&at)
        {
            return day;
        }
        let day = zoned(at).and_then(|z| {
            let start = z.start_of_day().ok()?;
            let next = start.tomorrow().ok()?;
            let number = start.date().since(jiff::civil::date(1970, 1, 1)).ok()?;
            let ms = |z: &jiff::ZonedDateTime| z.timestamp().as_millisecond().max(0) as u64;
            Some((ms(&start), ms(&next), i64::from(number.get_days())))
        });
        let day = day.unwrap_or((at, at + 1, 0));
        self.0.set(Some(day));
        day
    }

    fn number(&self, at: u64) -> i64 {
        self.of(at).2
    }

    fn start(&self, at: u64) -> u64 {
        self.of(at).0
    }
}

fn zoned(at: u64) -> Option<jiff::ZonedDateTime> {
    let at = jiff::Timestamp::from_millisecond(at as i64).ok()?;
    Some(at.to_zoned_datetime(jiff::tz::TimeZone::system()))
}

fn written(at: u64, format: &str) -> String {
    zoned(at).map_or_else(String::new, |z| z.strftime(format).to_string())
}

fn clock(at: u64) -> String {
    written(at, "%H:%M")
}

/// "Today", "Yesterday", "24 December", with the year when it is another.
fn day_name(at: u64, now: u64) -> String {
    let days = Days::default();
    match days.number(now) - days.number(at) {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ if written(at, "%Y") == written(now, "%Y") => written(at, "%-d %B"),
        _ => written(at, "%-d %B %Y"),
    }
}

/// What could not be written: from when, to when, and how many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gap {
    from: u64,
    to: u64,
    missing: i64,
}

/// Entries as they were read, the newest first.
#[derive(Default)]
pub(crate) struct Read {
    ids: Vec<i64>,
    entries: Vec<Entry>,
    gaps: Vec<Gap>,
    /// The last row of the log.
    last: i64,
}

impl Read {
    /// Puts what was read later in its place.
    fn add(&mut self, later: Read) {
        self.last = self.last.max(later.last);
        self.gaps.extend(later.gaps);
        self.gaps.sort_by_key(|g| std::cmp::Reverse(g.to));
        let old = self.ids.drain(..).zip(self.entries.drain(..));
        let mut all: Vec<(i64, Entry)> = later.ids.into_iter().zip(later.entries).collect();
        all.extend(old);
        all.sort_by_key(|(id, e)| std::cmp::Reverse((e.at, *id)));
        (self.ids, self.entries) = all.into_iter().unzip();
    }

    fn len(&self) -> usize {
        self.ids.len()
    }
}

pub(crate) struct DecisionsTab {
    /// Of the workspace whose log this is, once it was read.
    key: Option<WorkspaceKey>,
    /// Entries were removed: all is read again.
    stale: bool,
    since: u64,
    read: Read,
    /// What came while the user looks at something else in the list.
    waiting: Read,
    filter: Filter,
    time: Option<Time>,
    rows: Vec<Row>,
    /// How many entries match.
    found: usize,
    list: ListState,
    /// The entry that is open, and the folds that show each of theirs, by
    /// the id of the oldest one.
    open: Option<i64>,
    unfolded: HashSet<i64>,
    /// The row the arrows are on.
    selected: Option<usize>,
    focus: FocusHandle,
    text: Entity<InputState>,
    _typed: Subscription,
    chips: Vec<(Menu, Opener)>,
    menu: Option<(Menu, Entity<SelectMenu>, Vec<Pick>)>,
    /// Too narrow for all columns; the filters are behind a button then.
    narrow: bool,
    filters_shown: bool,
}

impl DecisionsTab {
    fn new(window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let text = cx.new(|cx| InputState::new(window, cx).placeholder("Filter"));
        let typed = cx.subscribe(&text, |this: &mut Shell, text, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(tab) = &mut this.decisions.tab
            {
                tab.filter.text = text.read(cx).value().to_string();
                tab.look();
                cx.notify();
            }
        });
        let chips = Menu::FILTERS.into_iter().chain([Menu::More]);
        Self {
            key: None,
            stale: false,
            since: 0,
            read: Read::default(),
            waiting: Read::default(),
            filter: Filter::default(),
            time: None,
            rows: Vec::new(),
            found: 0,
            list: ListState::new(0, ListAlignment::Top, px(600.)),
            open: None,
            unfolded: HashSet::new(),
            selected: None,
            focus: cx.focus_handle().tab_stop(true),
            text,
            _typed: typed,
            chips: chips.map(|m| (m, Opener::new(cx))).collect(),
            menu: None,
            narrow: false,
            filters_shown: false,
        }
    }

    fn chip(&self, menu: Menu) -> &Opener {
        let chip = self.chips.iter().find(|(m, _)| *m == menu);
        &chip.expect("each menu has one").1
    }

    /// The filter changed: the list starts at its top again.
    fn look(&mut self) {
        self.show_waiting();
        self.open = None;
        self.unfolded.clear();
        self.selected = None;
        self.find();
        self.list.scroll_to(ListOffset::default());
    }

    fn show_waiting(&mut self) {
        let waiting = std::mem::take(&mut self.waiting);
        self.read.add(waiting);
    }

    /// Finds the rows again and keeps the place in the list.
    fn find(&mut self) {
        let now = now_millis();
        self.filter.since = self.time.map(|t| t.since(now));
        let days = Days::default();
        let entries = &self.read.entries;
        let found = self.filter.find(entries);
        let folds = fold(entries, &found, |at| days.number(at));
        self.found = found.len();
        let since = self.filter.since.unwrap_or(0);
        let gaps = self.read.gaps.iter().enumerate();
        let mut gaps = gaps.filter(|(_, g)| g.to >= since).peekable();
        let mut rows = Vec::new();
        let mut today = None;
        let mut add = |rows: &mut Vec<Row>, at: u64, row: Row| {
            let day = days.number(at);
            if today != Some(day) {
                today = Some(day);
                rows.push(Row::Day(day_name(at, now)));
            }
            rows.push(row);
        };
        for (first, count) in folds {
            let newest = found[first];
            while let Some((ix, gap)) = gaps.next_if(|(_, g)| g.to >= entries[newest].at) {
                add(&mut rows, gap.to, Row::Gap(ix));
            }
            let oldest = found[first + count - 1];
            if count > 1 && self.unfolded.contains(&self.read.ids[oldest]) {
                for at in &found[first..first + count] {
                    add(&mut rows, entries[*at].at, Row::Entry(*at, 1));
                }
            } else {
                add(&mut rows, entries[newest].at, Row::Entry(newest, count));
            }
        }
        for (ix, gap) in gaps {
            add(&mut rows, gap.to, Row::Gap(ix));
        }
        let place = self.list.logical_scroll_top();
        self.list.reset(rows.len());
        self.list.scroll_to(place);
        self.rows = rows;
    }

    /// Nothing the user looks at would move.
    fn at_rest(&self) -> bool {
        let top = self.list.logical_scroll_top();
        self.open.is_none()
            && self.selected.is_none()
            && top.item_ix == 0
            && top.offset_in_item <= px(1.)
    }

    fn id_of(&self, row: usize) -> Option<i64> {
        match self.rows.get(row)? {
            Row::Entry(at, _) => self.read.ids.get(*at).copied(),
            _ => None,
        }
    }

    /// The oldest entry of the fold in `row`, when it holds several.
    fn fold_of(&self, row: usize) -> Option<i64> {
        let Row::Entry(at, count) = *self.rows.get(row)? else {
            return None;
        };
        if count < 2 {
            return None;
        }
        let found = self.filter.find(&self.read.entries);
        let first = found.binary_search(&at).ok()?;
        self.read.ids.get(*found.get(first + count - 1)?).copied()
    }

    /// How many of those that wait the filter lets through.
    fn news(&self) -> usize {
        self.filter.find(&self.waiting.entries).len()
    }
}

impl Shell {
    /// "Show Decisions", for one session from its menu.
    pub(crate) fn show_decisions(
        &mut self,
        session: Option<&SessionId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.decisions.tab.is_none() {
            self.decisions.tab = Some(DecisionsTab::new(window, cx));
        }
        self.select_center(CenterTab::Decisions, cx);
        if let Some(tab) = &mut self.decisions.tab {
            if let Some(id) = session {
                tab.filter = Filter {
                    session: Some(id.0.clone()),
                    ..Filter::default()
                };
                tab.time = None;
                let text = tab.text.clone();
                text.update(cx, |text, cx| text.set_value("", window, cx));
            }
            tab.look();
            window.focus(&tab.focus, cx);
        }
        self.write_decisions(cx);
    }

    pub(crate) fn close_decisions_tab(&mut self, cx: &mut Context<Self>) {
        self.decisions.tab = None;
        if self.center == CenterTab::Decisions {
            self.center = match self.previous {
                CenterTab::Decisions => CenterTab::Chat,
                other => self.live_tab(other, cx),
            };
        }
        self.groups_follow(cx);
        cx.notify();
    }

    fn decisions_look(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = &mut self.decisions.tab {
            tab.look();
        }
        cx.notify();
    }

    fn clear_decision_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = &mut self.decisions.tab else {
            return;
        };
        tab.filter = Filter::default();
        tab.time = None;
        window.focus(&tab.focus, cx);
        let text = tab.text.clone();
        text.update(cx, |text, cx| text.set_value("", window, cx));
        self.decisions_look(cx);
    }

    /// The present title of an entry's session.
    fn decision_title(&self, entry: &Entry, cx: &App) -> Option<String> {
        if let Some(title) = &entry.title {
            return Some(title.clone());
        }
        let id = SessionId(entry.session.clone()?);
        let session = self.agents.read(cx).session(&id);
        // An entry of a session that this window does not have.
        Some(session.map_or_else(|| "Session".into(), |s| s.info.title.clone()))
    }

    fn session_title(&self, id: &str, cx: &App) -> String {
        let session = self.agents.read(cx).session(&SessionId(id.to_owned()));
        session.map_or_else(|| "Session".into(), |s| s.info.title.clone())
    }

    fn decision_folder(&self, folder: &Path) -> String {
        crate::tasks_panel::folder_name(self, folder)
    }

    // The menus.

    fn decision_picks(&self, menu: Menu, cx: &App) -> Vec<(String, bool, Pick)> {
        let Some(tab) = &self.decisions.tab else {
            return Vec::new();
        };
        let filter = &tab.filter;
        let entries = || tab.read.entries.iter();
        /// "All sessions", then each there is.
        fn choices<T: Clone + PartialEq>(
            any: &str,
            all: impl IntoIterator<Item = (String, T)>,
            chosen: &Option<T>,
            pick: fn(Option<T>) -> Pick,
        ) -> Vec<(String, bool, Pick)> {
            let first = (any.to_owned(), chosen.is_none(), pick(None));
            let rest = all.into_iter().map(|(name, value)| {
                let on = chosen.as_ref() == Some(&value);
                (name, on, pick(Some(value)))
            });
            std::iter::once(first).chain(rest).collect()
        }
        let any = menu.any();
        match menu {
            Menu::Time => {
                let all = Time::ALL.map(|t| (t.label().to_owned(), t));
                choices(any, all, &tab.time, Pick::Time)
            }
            // The one used last comes first.
            Menu::Session => {
                let mut seen = HashSet::new();
                let ids = entries().filter_map(|e| e.session.clone());
                let mut ids: Vec<String> = ids.filter(|id| seen.insert(id.clone())).collect();
                if let Some(id) = filter.session.clone().filter(|id| !ids.contains(id)) {
                    ids.push(id);
                }
                let all = ids.into_iter().map(|id| (self.session_title(&id, cx), id));
                choices(any, all, &filter.session, Pick::Session)
            }
            Menu::Folder => {
                let folders = entries().filter_map(|e| e.folder.clone());
                let all: BTreeMap<PathBuf, String> = folders
                    .map(|f| (f.clone(), self.decision_folder(&f)))
                    .collect();
                let all = all.into_iter().map(|(f, name)| (name, f));
                choices(any, all, &filter.folder, Pick::Folder)
            }
            Menu::Agent => {
                let agents = entries().filter_map(|e| e.agent.clone());
                let all: BTreeMap<String, String> =
                    agents.map(|a| (self.agent_name(&a, cx), a)).collect();
                choices(any, all, &filter.agent, Pick::Agent)
            }
            Menu::Kind => {
                let all = Kind::ALL.map(|k| (k.label().to_owned(), k));
                choices(any, all, &filter.kind, Pick::Kind)
            }
            Menu::Outcome => {
                let all = Outcome::ALL.map(|o| (o.label().to_owned(), o));
                choices(any, all, &filter.outcome, Pick::Outcome)
            }
            Menu::Decider => {
                let all = Decider::ALL.map(|d| (d.label().to_owned(), d));
                choices(any, all, &filter.decider, Pick::Decider)
            }
            Menu::More => vec![("Clear Decision Log\u{2026}".into(), false, Pick::ClearLog)],
        }
    }

    fn open_decisions_menu(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        let picks = self.decision_picks(menu, cx);
        let row = |(name, on, _): &(String, bool, Pick)| {
            select_menu::Row::new(brings::plain(name), None::<SharedString>, *on)
        };
        let choices = Choices::Fixed(picks.iter().map(row).collect());
        let view = cx.new(|cx| SelectMenu::new(menu.label(), choices, window, cx));
        cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            let Some(tab) = &mut this.decisions.tab else {
                return;
            };
            let picks = tab.menu.take().map(|(.., picks)| picks);
            window.focus(&tab.chip(menu).focus, cx);
            cx.notify();
            if let SelectEvent::Choose(at, _) = event
                && let Some(pick) = picks.and_then(|p| p.into_iter().nth(*at))
            {
                this.pick_decisions(pick, window, cx);
            }
        })
        .detach();
        if let Some(tab) = &mut self.decisions.tab {
            let picks = picks.into_iter().map(|(.., pick)| pick).collect();
            tab.menu = Some((menu, view, picks));
        }
        cx.notify();
    }

    fn pick_decisions(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = &mut self.decisions.tab else {
            return;
        };
        match pick {
            Pick::Time(time) => tab.time = time,
            Pick::Session(session) => tab.filter.session = session,
            Pick::Folder(folder) => tab.filter.folder = folder,
            Pick::Agent(agent) => tab.filter.agent = agent,
            Pick::Kind(kind) => tab.filter.kind = kind,
            Pick::Outcome(outcome) => tab.filter.outcome = outcome,
            Pick::Decider(decider) => tab.filter.decider = decider,
            Pick::ClearLog => return self.ask_to_clear_decisions(window, cx),
        }
        self.decisions_look(cx);
    }

    /// Whether there is a log, for the palette.
    pub(crate) fn has_decisions(&self) -> Result<(), &'static str> {
        match self.workspace.key() {
            Some(_) => Ok(()),
            None => Err("no folder is open"),
        }
    }

    pub(crate) fn ask_to_clear_decisions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.decisions.tab.as_ref();
        let count = count.map(|t| t.read.len() + t.waiting.len());
        let what = match count {
            Some(1) => "The one entry of this workspace is deleted.".to_owned(),
            Some(n) if n > 0 => format!("All {n} entries of this workspace are deleted."),
            _ => "All entries of this workspace are deleted.".to_owned(),
        };
        let shell = cx.entity().downgrade();
        dialog::destructive(
            Destructive {
                title: "Clear the decision log?".into(),
                names: Vec::new(),
                consequence: format!("{what} Rules, settings, trust and chats stay as they are.")
                    .into(),
                confirm: "Clear Log".into(),
                on_confirm: Rc::new(move |_, cx| {
                    shell.update(cx, |this, cx| this.clear_decisions(cx)).ok();
                }),
                typed: None,
            },
            window,
            cx,
        );
    }

    // What an entry offers.

    /// A click on a row or Enter: a fold shows each of its entries, an entry
    /// opens or closes.
    fn use_decision(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(tab) = &mut self.decisions.tab else {
            return;
        };
        let Some(id) = tab.id_of(row) else {
            return;
        };
        tab.selected = Some(row);
        if let Some(fold) = tab.fold_of(row) {
            tab.unfolded.insert(fold);
            tab.open = None;
            tab.find();
        } else {
            tab.open = (tab.open != Some(id)).then_some(id);
            tab.list.remeasure_items(0..tab.rows.len());
            tab.list.scroll_to_reveal_item(row);
        }
        cx.notify();
    }

    fn decision_in_chat(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = entry.session.clone().map(SessionId) else {
            return;
        };
        self.show_session(&id, window, cx);
        // A side chat has a chat of its own, which ends with it.
        if entry.title.is_some() || self.agents.read(cx).session(&id).is_none() {
            return;
        }
        match &entry.place {
            Some(Place::Call(call)) => {
                (self.agents).update(cx, |agents, cx| agents.reveal_call(&id, call, cx))
            }
            Some(Place::Step(at)) => self.show_step(&id, *at, window, cx),
            None => {}
        }
    }

    /// Where Settings shows `scope`; `None` when its folder is not open.
    fn settings_scope(&self, scope: &Scope) -> Option<GeneralScope> {
        match scope {
            Scope::Default | Scope::User => Some(GeneralScope::User),
            Scope::Workspace => Some(GeneralScope::Workspace),
            Scope::Folder(root) => {
                let open = self.workspace.projects.iter().any(|p| p.root == *root);
                open.then(|| GeneralScope::Folder(root.clone()))
            }
        }
    }

    /// What a layer says of permissions now.
    fn permission_layer(&self, scope: &GeneralScope) -> PermissionLayer {
        let value = self.settings.layer_value(scope.scope(), "permissions");
        value.map_or_else(PermissionLayer::default, |v| PermissionLayer::parse(v).0)
    }

    fn removed_since(&self, setting: &Setting, scope: &Scope) -> bool {
        match self.settings_scope(scope) {
            Some(shown) => !still_there(setting, scope, &self.permission_layer(&shown)),
            None => true,
        }
    }

    /// Settings › Permissions at the scope, with the setting marked.
    pub(crate) fn show_permission(
        &mut self,
        setting: &Setting,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shown) = self.settings_scope(scope) else {
            return;
        };
        self.open_settings(cx);
        self.settings_section = crate::settings_view::SettingsSection::Permissions;
        self.select_general_scope(shown, window, cx);
        self.permissions_page.mark(setting.clone());
        cx.notify();
    }

    // Keys.

    fn decisions_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let Some(tab) = &mut self.decisions.tab else {
            return;
        };
        if stroke.modifiers.secondary(cx) && stroke.key == "f" {
            cx.stop_propagation();
            let text = tab.text.clone();
            return text.update(cx, |text, cx| text.focus(window, cx));
        }
        let list = tab.focus.is_focused(window);
        if stroke.key == "escape" {
            if list && tab.open.is_some() {
                tab.open = None;
                tab.list.remeasure_items(0..tab.rows.len());
            } else if !list {
                // From a button back to the list.
                window.focus(&tab.focus, cx);
            } else {
                return;
            }
            cx.stop_propagation();
            return cx.notify();
        }
        // The buttons of an entry and the text have their own.
        if !list {
            return;
        }
        if stroke.modifiers.secondary(cx) && stroke.key == "c" {
            if let Some(Row::Entry(at, _)) = tab.selected.and_then(|ix| tab.rows.get(ix)) {
                let what = tab.read.entries[*at].what.clone();
                cx.write_to_clipboard(ClipboardItem::new_string(what));
                cx.stop_propagation();
            }
            return;
        }
        if stroke.modifiers.modified() {
            return;
        }
        let is_entry = |ix: &usize| matches!(tab.rows[*ix], Row::Entry(..));
        let all = 0..tab.rows.len();
        let to = match stroke.key.as_str() {
            "down" => (tab.selected.map_or(0, |ix| ix + 1)..all.end).find(is_entry),
            "up" => (0..tab.selected.unwrap_or(all.end)).rev().find(is_entry),
            "home" => all.clone().find(is_entry),
            "end" => all.clone().rev().find(is_entry),
            "enter" | "space" => {
                cx.stop_propagation();
                if let Some(row) = tab.selected {
                    self.use_decision(row, cx);
                }
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        if let Some(to) = to {
            tab.selected = Some(to);
            // With the heading over the first.
            tab.list.scroll_to_reveal_item(if to == 1 { 0 } else { to });
            cx.notify();
        }
    }

    // Drawing.

    pub(crate) fn decisions_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(tab) = &self.decisions.tab else {
            return div().into_any_element();
        };
        let total = tab.read.len();
        let count = match tab.filter.is_empty() {
            true if total == 1 => "1 entry".to_owned(),
            true => format!("{total} entries"),
            false => format!("{} of {total}", tab.found),
        };
        let empty = total == 0 && tab.read.gaps.is_empty() && tab.key.is_some();
        let body = match () {
            () if empty => self.no_decisions(tab.since),
            () if tab.rows.is_empty() && tab.key.is_some() => no_match(cx),
            () => {
                let state = tab.list.clone();
                let rows = list(
                    state.clone(),
                    cx.processor(|this, ix, _, cx| this.decision_row(ix, cx)),
                );
                div()
                    .relative()
                    .size_full()
                    .child(rows.size_full())
                    .vertical_scrollbar(&state)
                    .into_any_element()
            }
        };
        let news = match tab.waiting.len() {
            0 => 0,
            _ => tab.news(),
        };
        let pill = (news > 0).then(|| {
            div()
                .absolute()
                .top(size(theme::SPACE_6))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("decisions-new")
                        .role(Role::Button)
                        .tab_index(0)
                        .aria_label(format!("{news} new"))
                        .h(size(theme::SPACE_24))
                        .px(size(theme::SPACE_10))
                        .flex()
                        .items_center()
                        .gap(size(theme::SPACE_5))
                        .rounded_full()
                        .cursor_pointer()
                        .bg(color(theme::fill(theme::PRIMARY)))
                        .text_color(color(theme::ON_FILL))
                        .text_size(theme::text(theme::TEXT_SM))
                        .font_weight(FontWeight::MEDIUM)
                        .child(codicon(Codicon::ArrowUp, theme::TEXT_BASE, theme::ON_FILL))
                        .child(format!("{news} new"))
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.decisions_look(cx)),
                        )
                        .test_support(),
                )
        });
        let focus = tab.focus.clone();
        let label = format!("Decisions, {count}");
        let head = self.decisions_head(tab, count, cx);
        let measured = cx.entity().downgrade();
        let was = tab.narrow;
        div()
            .id("decisions")
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.decisions_key(event, window, cx)
            }))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let narrow = bounds.size.width < size(theme::DECISIONS_NARROW);
                        if narrow != was {
                            let shell = measured.clone();
                            cx.defer(move |cx| {
                                let _ = shell.update(cx, |this, cx| {
                                    if let Some(tab) = &mut this.decisions.tab {
                                        tab.narrow = narrow;
                                        tab.list.remeasure_items(0..tab.rows.len());
                                        cx.notify();
                                    }
                                });
                            });
                        }
                    },
                    |_, _, _, _| (),
                )
                .absolute()
                .size_full(),
            )
            .child(head)
            .child(
                div()
                    .id("decisions-list")
                    .role(Role::List)
                    .aria_label(label)
                    .track_focus(&focus)
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .children(pill)
                    .test_support(),
            )
            .child(
                div()
                    .id("decisions-not-in-it")
                    .aria_label(NOT_IN_IT)
                    .flex_shrink_0()
                    .flex()
                    .gap(size(theme::SPACE_8))
                    .py(size(theme::SPACE_8))
                    .px(size(theme::SPACE_12))
                    .border_t_1()
                    .border_color(color(theme::BORDER))
                    .text_size(theme::text(theme::TEXT_SM))
                    .text_color(color(theme::MUTED))
                    .child(div().pt(size(theme::SPACE_2)).child(codicon(
                        Codicon::Info,
                        theme::TEXT_BASE,
                        theme::MUTED,
                    )))
                    .child(div().flex_1().min_w_0().child(NOT_IN_IT))
                    .test_support(),
            )
            .test_support()
            .into_any_element()
    }

    /// The open menu, over the window.
    pub(crate) fn decisions_overlay(&self) -> Option<AnyElement> {
        let tab = self.decisions.tab.as_ref()?;
        let (menu, view, _) = tab.menu.as_ref()?;
        let shown = self.center == CenterTab::Decisions;
        let left = *menu != Menu::More;
        shown.then(|| select_menu::overlay(view, tab.chip(*menu).at.get(), left))
    }

    fn decisions_head(
        &self,
        tab: &DecisionsTab,
        count: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let field = div()
            .id("decisions-text")
            .h(theme::room(theme::FIELD_HEIGHT, theme::TEXT_SM))
            // At its narrowest where the filters need the room.
            .w(size(theme::DECISIONS_FIELD_NARROW))
            .flex_grow(1.)
            .max_w(size(theme::DECISIONS_FIELD))
            .flex()
            .items_center()
            .gap(size(theme::SPACE_6))
            .px(size(theme::SPACE_8))
            .rounded(size(theme::RADIUS_BUTTON))
            .border_1()
            .border_color(color(theme::BORDER_STRONG))
            .bg(color(theme::SUNKEN))
            .text_size(theme::text(theme::TEXT_SM))
            // Before the field takes the key for itself.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape"
                    && let Some(tab) = &mut this.decisions.tab
                {
                    cx.stop_propagation();
                    tab.filter.text.clear();
                    window.focus(&tab.focus, cx);
                    let text = tab.text.clone();
                    text.update(cx, |text, cx| text.set_value("", window, cx));
                    this.decisions_look(cx);
                }
            }))
            .child(codicon(Codicon::Search, theme::TEXT_BASE, theme::MUTED))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&tab.text).appearance(false).px_0()),
            )
            .test_support();
        let chips =
            |cx: &mut Context<Self>| Menu::FILTERS.map(|menu| self.decisions_chip(tab, menu, cx));
        let filters = tab.narrow.then(|| {
            let chosen = tab.filter.chosen();
            let on = chosen > 0 || tab.filters_shown;
            chip()
                .id("decisions-filters")
                .role(Role::Button)
                .tab_index(0)
                .aria_label(match chosen {
                    0 => "Filters".to_owned(),
                    n => format!("Filters, {n} chosen"),
                })
                .aria_expanded(tab.filters_shown)
                .h(theme::room(theme::FIELD_HEIGHT, theme::TEXT_SM))
                .cursor_pointer()
                .when(on, |c| c.border_color(color(theme::PRIMARY)))
                .child(codicon(Codicon::Filter, theme::TEXT_BASE, theme::MUTED))
                .children((chosen > 0).then(|| chosen.to_string()))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some(tab) = &mut this.decisions.tab {
                        tab.filters_shown = !tab.filters_shown;
                    }
                    cx.notify();
                }))
                .test_support()
        });
        let left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(size(theme::SPACE_6))
            .child(field)
            .children(filters)
            .when(!tab.narrow, |row| row.children(chips(cx)));
        let right = div()
            .flex_shrink_0()
            .h(theme::room(theme::FIELD_HEIGHT, theme::TEXT_SM))
            .flex()
            .items_center()
            .gap(size(theme::SPACE_6))
            .child(
                div()
                    .id("decisions-count")
                    .aria_label(count.clone())
                    .text_size(theme::text(theme::TEXT_SM))
                    .text_color(color(theme::MUTED))
                    .whitespace_nowrap()
                    .child(count)
                    .test_support(),
            )
            .children((!tab.filter.is_empty()).then(|| {
                link(
                    "decisions-clear-filters",
                    "Clear",
                    cx,
                    |this, window, cx| this.clear_decision_filters(window, cx),
                )
            }))
            .child(self.decisions_chip(tab, Menu::More, cx));
        let row = div()
            .flex()
            .gap(size(theme::SPACE_6))
            .child(left)
            .child(right);
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(size(theme::SPACE_6))
            .py(size(theme::SPACE_8))
            .px(size(theme::SPACE_12))
            .border_b_1()
            .border_color(color(theme::BORDER))
            .child(row)
            .when(tab.narrow && tab.filters_shown, |head| {
                let chips = div().flex().flex_wrap().gap(size(theme::SPACE_6));
                head.child(chips.children(Menu::FILTERS.map(|m| self.decisions_chip(tab, m, cx))))
            })
            .into_any_element()
    }

    /// What a filter is set to.
    fn decision_choice(&self, tab: &DecisionsTab, menu: Menu, cx: &App) -> Option<String> {
        let filter = &tab.filter;
        match menu {
            Menu::Time => tab.time.map(|t| t.label().into()),
            Menu::Session => (filter.session.as_ref()).map(|id| self.session_title(id, cx)),
            Menu::Folder => filter.folder.as_ref().map(|f| self.decision_folder(f)),
            Menu::Agent => filter.agent.as_ref().map(|a| self.agent_name(a, cx)),
            Menu::Kind => filter.kind.map(|k| k.label().into()),
            Menu::Outcome => filter.outcome.map(|o| o.label().into()),
            Menu::Decider => filter.decider.map(|d| d.label().into()),
            Menu::More => None,
        }
    }

    fn decisions_chip(&self, tab: &DecisionsTab, menu: Menu, cx: &mut Context<Self>) -> AnyElement {
        let opener = tab.chip(menu).clone();
        let open = tab.menu.as_ref().is_some_and(|(m, ..)| *m == menu);
        let chosen = self.decision_choice(tab, menu, cx);
        let on = chosen.is_some();
        let spoken = match (&chosen, menu) {
            (_, Menu::Time | Menu::More) | (None, _) => None,
            (Some(value), _) => Some(format!("{}: {value}", menu.label())),
        };
        let text = chosen.unwrap_or_else(|| menu.label().into());
        let face = chip()
            .id(menu.id())
            .track_focus(&opener.focus)
            .role(Role::ComboBox)
            .aria_label(spoken.unwrap_or_else(|| text.clone()))
            .h(theme::room(theme::FIELD_HEIGHT, theme::TEXT_SM))
            .px(size(theme::SPACE_8))
            .rounded(size(theme::RADIUS_BUTTON))
            .text_size(theme::text(theme::TEXT_SM))
            .cursor_pointer()
            .map(|c| match menu {
                Menu::More => c
                    .border_color(gpui_kit::transparent_black())
                    .bg(gpui_kit::transparent_black())
                    .child(codicon(
                        Codicon::Ellipsis,
                        theme::ICON_SIZE_SMALL,
                        theme::MUTED,
                    )),
                _ => c
                    .text_color(color(match on {
                        true => theme::FOREGROUND_BRIGHT,
                        false => theme::MUTED,
                    }))
                    .child(
                        div()
                            .max_w(size(theme::DECISIONS_CHOICE))
                            .truncate()
                            .child(brings::plain(&text)),
                    )
                    .child(arrow()),
            })
            .when(on || open, |c| c.border_color(color(theme::PRIMARY)))
            .focus_visible(|c| c.border_color(color(theme::PRIMARY)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.open_decisions_menu(menu, window, cx)
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "down" && !event.keystroke.modifiers.modified() {
                    this.open_decisions_menu(menu, window, cx);
                    cx.stop_propagation();
                }
            }))
            .test_support();
        div()
            .relative()
            .flex_shrink_0()
            .child(face)
            .child(
                canvas(move |bounds, _, _| opener.at.set(bounds), |_, _, _, _| ())
                    .absolute()
                    .inset_0(),
            )
            .into_any_element()
    }

    fn no_decisions(&self, since: u64) -> AnyElement {
        let day = written(since, "%-d %B %Y");
        let text = format!(
            "Coris keeps them since {day}. Every request that you or Coris answer, and every \
             command, edit and fetch an agent runs without asking, will be here."
        );
        div()
            .id("decisions-none")
            .aria_label(format!("No decisions yet. {text}"))
            .py(size(theme::DECISIONS_NONE_TOP))
            .px(size(theme::SPACE_16))
            .flex()
            .flex_col()
            .items_center()
            .gap(size(theme::SPACE_8))
            .child(codicon(Codicon::History, theme::SPACE_24, theme::MUTED))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(theme::FOREGROUND_BRIGHT))
                    .child("No decisions yet"),
            )
            .child(
                div()
                    .max_w(size(theme::DECISIONS_NONE_WIDTH))
                    .text_center()
                    .child(text),
            )
            .test_support()
            .into_any_element()
    }

    fn decision_row(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(tab) = &self.decisions.tab else {
            return div().into_any_element();
        };
        match tab.rows.get(ix) {
            Some(Row::Day(name)) => div()
                .w_full()
                .h(theme::room(theme::DECISIONS_DAY, theme::TEXT_XS))
                .flex()
                .items_center()
                .px(size(theme::SPACE_12))
                .bg(color(theme::PANEL))
                .text_size(theme::text(theme::TEXT_XS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme::MUTED))
                .child(name.clone())
                .into_any_element(),
            Some(Row::Gap(at)) => gap_row(*at, &tab.read.gaps[*at]),
            Some(Row::Entry(at, count)) => {
                let entry = &tab.read.entries[*at];
                let open = tab.open == Some(tab.read.ids[*at]);
                let selected = tab.selected == Some(ix);
                let (narrow, count) = (tab.narrow, *count);
                let line = self.decision_line(ix, entry, count, narrow, cx);
                let detail = open.then(|| self.decision_detail(ix, &entry.clone(), cx));
                div()
                    .w_full()
                    .when(selected || open, |row| row.bg(color(theme::SELECTED)))
                    .child(line)
                    .children(detail)
                    .into_any_element()
            }
            None => div().into_any_element(),
        }
    }

    fn decision_line(
        &self,
        ix: usize,
        entry: &Entry,
        count: usize,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let time = clock(entry.at);
        let title = self.decision_title(entry, cx);
        let agent = entry.agent.as_ref().map(|a| self.agent_name(a, cx));
        let what = brings::plain(&entry.what);
        let mut spoken = vec![
            time.clone(),
            entry.outcome.label().to_lowercase(),
            what.clone(),
        ];
        let by = by_text(entry);
        if entry.outcome != Outcome::NotAsked {
            spoken.push(by.replace('`', ""));
        }
        if count > 1 {
            spoken.push(format!("{count} times"));
        }
        spoken.extend(title.clone());
        spoken.extend(agent.clone());
        let (icon, tint) = outcome_icon(entry.outcome);
        let by_tint = match (&entry.by, entry.outcome) {
            (By::Outside(_), _) => theme::WARNING,
            (_, Outcome::Denied) => theme::DANGER,
            (_, Outcome::NotAsked) => theme::SUBTLE,
            _ => theme::MUTED,
        };
        let not_asked = (entry.outcome == Outcome::NotAsked).then(|| not_asked_text(&agent));
        let chip = (count > 1).then(|| {
            div()
                .flex_shrink_0()
                .px(size(theme::SPACE_6))
                .rounded(size(theme::RADIUS_CARD))
                .bg(color(theme::BORDER_STRONG))
                .text_size(theme::text(theme::TEXT_XS))
                .text_color(color(theme::FOREGROUND_BRIGHT))
                .child(format!("\u{d7} {count}"))
        });
        let small = |text: String| {
            div()
                .flex_shrink_0()
                .font_family(Fonts::mono(cx))
                .text_size(theme::code(theme::TEXT_BRANCH))
                .text_color(color(theme::MUTED))
                .child(text)
        };
        let decided = div()
            .id(eid("decision-by", ix))
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(theme::text(theme::TEXT_SM))
            .text_color(color(by_tint))
            .child(ticked(&by, cx))
            .when_some(not_asked, |by, text| {
                by.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
            });
        let words = div()
            .min_w_0()
            .overflow_hidden()
            .text_color(color(theme::FOREGROUND_BRIGHT))
            .child(what_text(entry, what, cx));
        let base = div()
            .id(eid("decision", ix))
            .role(Role::ListItem)
            .aria_label(spoken.join(", "))
            .w_full()
            .flex()
            .items_center()
            .gap(size(theme::SPACE_10))
            .px(size(theme::SPACE_12))
            .cursor_pointer()
            .hover(|row| row.bg(color(theme::SELECTED)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                if let Some(tab) = &this.decisions.tab {
                    window.focus(&tab.focus, cx);
                }
                this.use_decision(ix, cx)
            }));
        let icon = codicon(icon, theme::DECISIONS_ICON, tint);
        if narrow {
            return base
                .h(theme::room(theme::DECISIONS_ROW_NARROW, theme::TEXT_BASE))
                .child(icon)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(size(theme::SPACE_8))
                                .child(words)
                                .children(chip),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(size(theme::SPACE_6))
                                .child(small(time))
                                .child(decided),
                        ),
                )
                .test_support()
                .into_any_element();
        }
        base.h(theme::room(theme::DECISIONS_ROW, theme::TEXT_BASE))
            .child(small(time).w(size(theme::DECISIONS_TIME)))
            .child(icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(size(theme::SPACE_8))
                    .child(words)
                    .children(chip),
            )
            .child(decided.w(size(theme::DECISIONS_BY)).flex_shrink_0())
            .child(
                div()
                    .w(size(theme::DECISIONS_SESSION))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(size(theme::SPACE_6))
                    .text_size(theme::text(theme::TEXT_SM))
                    .text_color(color(theme::MUTED))
                    .children(title.map(|title| {
                        div()
                            .flex()
                            .min_w_0()
                            .items_center()
                            .gap(size(theme::SPACE_6))
                            .child(dot(theme::AGENT, theme::DOT_SIZE))
                            .child(div().min_w_0().truncate().child(brings::plain(&title)))
                    })),
            )
            .test_support()
            .into_any_element()
    }

    fn decision_detail(&self, ix: usize, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let mono = Fonts::mono(cx);
        let agent = entry.agent.as_ref().map(|a| self.agent_name(a, cx));
        let muted = |text: String| div().text_color(color(theme::MUTED)).child(text);
        let mut facts: Vec<(&'static str, AnyElement)> = Vec::new();
        let setting = entry.setting();
        let changed = entry.kind == Kind::Permissions;
        let removed = !changed
            && (setting.as_ref())
                .is_some_and(|(setting, scope)| self.removed_since(setting, scope));
        if let Some(change) = &entry.change {
            facts.push(("Before", brings::plain(&change.before).into_any_element()));
            facts.push(("After", brings::plain(&change.after).into_any_element()));
        }
        let mut row = |name, value: AnyElement| facts.push((name, value));
        match (&entry.by, changed) {
            (By::Outside(file), _) => {
                let file = crate::settings_view::short_path(file);
                row(
                    "File",
                    div()
                        .font_family(mono.clone())
                        .child(file)
                        .into_any_element(),
                );
                let who = "Not in Coris\u{2019}s settings: an editor, a pull or an agent";
                row("Changed by", who.into_any_element());
            }
            (_, true) => row("Changed by", ticked(&entry.by.label(), cx)),
            _ => {
                let text = match (&entry.by, entry.outcome) {
                    (By::Nobody, Outcome::Cancelled) => {
                        "Nobody. The turn was stopped, or Coris closed.".to_owned()
                    }
                    (By::Nobody, _) => format!("Nobody. {}", not_asked_text(&agent)),
                    // The agent remembers an address; for the rest Coris
                    // answers, which is an entry each time.
                    (By::You(Lasts::Session), Outcome::Allowed) if entry.kind == Kind::Fetch => {
                        "You, for this session. Later ones like it read \u{201c}Not asked\u{201d}."
                            .to_owned()
                    }
                    (by, outcome) => decided_text(by, outcome),
                };
                let value = div()
                    .flex()
                    .flex_wrap()
                    .gap(size(theme::SPACE_6))
                    .child(ticked(&text, cx))
                    .when(removed, |v| {
                        v.child(
                            div()
                                .id(eid("decision-removed", ix))
                                .text_color(color(theme::WARNING))
                                .child("Removed since")
                                .test_support(),
                        )
                    });
                row("Decided by", value.into_any_element());
            }
        }
        if let Some(title) = self.decision_title(entry, cx) {
            let mut more = String::new();
            let subagent = entry.subagent.as_ref().map(|s| format!("subagent {s}"));
            for part in agent.iter().chain(&subagent) {
                more.push_str(&format!(" \u{b7} {}", brings::plain(part)));
            }
            let value = div()
                .flex()
                .flex_wrap()
                .child(brings::plain(&title))
                .child(muted(more));
            row("Session", value.into_any_element());
        }
        if let Some(folder) = &entry.folder {
            row("Folder", self.decision_folder(folder).into_any_element());
        }
        row(
            "Time",
            written(entry.at, "%-d %B %Y, %H:%M:%S").into_any_element(),
        );

        let whole = brings::whole(&entry.what);
        let code = (!changed && entry.kind != Kind::Session).then(|| {
            div()
                .id(eid("decision-whole", ix))
                .aria_label(whole.clone())
                .max_h(
                    theme::code_line(theme::DECISIONS_LINE, theme::TEXT_BASE) * 12.
                        + size(theme::SPACE_16),
                )
                .overflow_y_scroll()
                .py(size(theme::SPACE_8))
                .px(size(theme::SPACE_10))
                .rounded(size(theme::RADIUS_BUTTON))
                .bg(color(theme::SUNKEN))
                .font_family(mono.clone())
                .text_size(theme::code(theme::TEXT_BASE))
                .line_height(theme::code_line(theme::DECISIONS_LINE, theme::TEXT_BASE))
                .text_color(color(theme::FOREGROUND_BRIGHT))
                .child(crate::folder_contents::list::marked(whole))
                .test_support()
        });

        let button = |name: &'static str, label: &'static str| {
            dialog::button(name, label.into(), theme::ELEVATED)
                .tab_index(0)
                .text_color(color(theme::FOREGROUND_BRIGHT))
                .border_color(color(theme::BORDER_STRONG))
        };
        let mut buttons = Vec::new();
        if entry.session.is_some() {
            let entry = entry.clone();
            buttons.push(
                button("decision-open-chat", "Open in Chat").on_click(cx.listener(
                    move |this, _: &ClickEvent, window, cx| {
                        this.decision_in_chat(&entry, window, cx)
                    },
                )),
            );
        }
        if let Some((setting, scope)) = setting
            && !removed
            && self.settings_scope(&scope).is_some()
        {
            let label = match (&setting, changed) {
                (Setting::Rule(..), false) => "Show Rule",
                _ => "Show Setting",
            };
            buttons.push(button("decision-show-rule", label).on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| {
                    this.show_permission(&setting, &scope, window, cx)
                },
            )));
        }
        // A command that is refused already needs no rule.
        if entry.kind == Kind::Command {
            let entry = entry.clone();
            let deny = button("decision-deny", "Deny Such Commands\u{2026}");
            buttons.push(
                deny.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.ask_to_deny(&entry, window, cx)
                })),
            );
        }
        let facts = facts.into_iter().map(|(name, value)| {
            div()
                .flex()
                .gap(size(theme::SPACE_10))
                .child(
                    muted(name.to_owned())
                        .w(size(theme::DECISIONS_FACT))
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(color(theme::FOREGROUND_BRIGHT))
                        .child(value),
                )
        });
        div()
            .id(eid("decision-detail", ix))
            .px(size(theme::SPACE_12))
            .pt(size(theme::SPACE_4))
            .pb(size(theme::SPACE_12))
            .flex()
            .flex_col()
            .gap(size(theme::SPACE_10))
            .children(code)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(size(theme::SPACE_4))
                    .text_size(theme::text(theme::TEXT_SM))
                    .children(facts),
            )
            .when(!buttons.is_empty(), |detail| {
                let row = div().flex().flex_wrap().gap(size(theme::SPACE_8));
                detail.child(row.children(buttons))
            })
            .test_support()
            .into_any_element()
    }
}

fn outcome_icon(outcome: Outcome) -> (Codicon, u32) {
    match outcome {
        Outcome::Allowed => (Codicon::Check, theme::SUCCESS),
        Outcome::Denied => (Codicon::CircleSlash, theme::DANGER),
        Outcome::Cancelled => (Codicon::Close, theme::MUTED),
        Outcome::NotAsked => (Codicon::Remove, theme::SUBTLE),
        Outcome::Changed => (Codicon::Shield, theme::PRIMARY),
    }
}

/// The column "decided by": what was not decided says so.
fn by_text(entry: &Entry) -> String {
    match (&entry.by, entry.outcome) {
        (By::Nobody, outcome) => outcome.label().into(),
        (by, _) => by.label(),
    }
}

fn not_asked_text(agent: &Option<String>) -> String {
    let agent = agent.as_deref().unwrap_or("The agent");
    format!("{agent} ran this by its own rules, without asking Coris.")
}

/// "Rule `npm *`, allowed · web"; several rules each by their own.
fn decided_text(by: &By, outcome: Outcome) -> String {
    let By::Rules(rules) = by else {
        return by.label();
    };
    let done = outcome.label().to_lowercase();
    let rules = rules.iter();
    let rules =
        rules.map(|(rule, scope)| format!("Rule `{rule}`, {done} \u{b7} {}", scope.label()));
    rules.collect::<Vec<_>>().join("\n")
}

/// Text with what stands between backticks in the code font. A pattern can
/// hold backticks itself: of each line, the first and the last count.
fn ticked(text: &str, cx: &App) -> AnyElement {
    let mono = Fonts::mono(cx);
    let lines = text.split('\n').map(|line| {
        let line = brings::plain(line);
        let ticks = line.find('`').zip(line.rfind('`')).filter(|(a, b)| a < b);
        let Some((from, to)) = ticks else {
            return div().child(line);
        };
        let code = div()
            .font_family(mono.clone())
            .child(line[from + 1..to].to_owned());
        let (before, after) = (line[..from].to_owned(), line[to + 1..].to_owned());
        div()
            .flex()
            .items_center()
            .child(before)
            .child(code)
            .child(after)
    });
    div().children(lines.collect::<Vec<_>>()).into_any_element()
}

/// What an entry is about: code, but for talk between sessions and for
/// changes, where only a pattern is.
fn what_text(entry: &Entry, what: String, cx: &App) -> AnyElement {
    let mono = |text: String| {
        div()
            .font_family(Fonts::mono(cx))
            .text_size(theme::code(theme::TEXT_BASE))
            .truncate()
            .child(crate::folder_contents::list::marked(text))
    };
    let rule = entry.change.as_ref().and_then(|c| match &c.setting {
        Some((Setting::Rule(_, pattern) | Setting::SecretFile(pattern), _)) => {
            Some(brings::plain(pattern))
        }
        _ => None,
    });
    match (entry.kind, rule) {
        (Kind::Permissions, Some(rule)) if what.ends_with(&rule) => {
            let name = what[..what.len() - rule.len()].to_owned();
            div()
                .flex()
                .items_center()
                .whitespace_nowrap()
                .child(name)
                .child(mono(rule))
                .into_any_element()
        }
        (Kind::Permissions | Kind::Session, _) => div().truncate().child(what).into_any_element(),
        _ => mono(what).into_any_element(),
    }
}

fn gap_row(ix: usize, gap: &Gap) -> AnyElement {
    let many = match gap.missing {
        1 => "1 entry is missing".to_owned(),
        n => format!("{n} entries are missing"),
    };
    let text = match (clock(gap.from), clock(gap.to)) {
        (from, to) if from == to => format!("{from}: {many}"),
        (from, to) => format!("{from} to {to}: {many}"),
    };
    div()
        .id(eid("decisions-gap", ix))
        .aria_label(text.clone())
        .w_full()
        .h(theme::room(theme::DECISIONS_ROW, theme::TEXT_SM))
        .flex()
        .items_center()
        .gap(size(theme::SPACE_10))
        .px(size(theme::SPACE_12))
        .bg(color(theme::WARNING_TINT))
        .text_size(theme::text(theme::TEXT_SM))
        .text_color(color(theme::FOREGROUND_BRIGHT))
        .child(div().w(size(theme::DECISIONS_TIME)).flex_shrink_0())
        .child(codicon(
            Codicon::Warning,
            theme::DECISIONS_ICON,
            theme::WARNING,
        ))
        .child(text)
        .test_support()
        .into_any_element()
}

fn link(
    id: &'static str,
    text: &'static str,
    cx: &mut Context<Shell>,
    run: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .aria_label(text)
        .flex_shrink_0()
        .cursor_pointer()
        .text_size(theme::text(theme::TEXT_TAB))
        .text_color(color(theme::PRIMARY))
        .child(text)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| run(this, window, cx)))
        .test_support()
        .into_any_element()
}

fn no_match(cx: &mut Context<Shell>) -> AnyElement {
    div()
        .id("decisions-no-match")
        .py(size(theme::SPACE_24))
        .flex()
        .flex_col()
        .items_center()
        .gap(size(theme::SPACE_8))
        .child(
            div()
                .text_color(color(theme::FOREGROUND_BRIGHT))
                .child("No entry matches"),
        )
        .child(link(
            "decisions-clear-all-filters",
            "Clear Filters",
            cx,
            |this, window, cx| this.clear_decision_filters(window, cx),
        ))
        .test_support()
        .into_any_element()
}
