//! The file-transfer page (`FileTransfer`, `FolderView` and `JobTable` in
//! src/ui/file_transfer.tis): local and remote folders side by side and the job queue.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    rc::Rc,
};

use ::base::{fs, message_proto::FileEntry};
use ui_gpui::gpui_kit::{
    component::{
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        Disableable as _,
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex, ActiveTheme as _, Sizable as _, WindowExt as _,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::{
    icons, path_icon,
    session::{FileEvent, GpuiSession},
    translate, Palette,
};
use crate::client::FileManager;

const NAME_MIN_W: f32 = 120.;
const LOCAL: usize = 0;
const REMOTE: usize = 1;
const ROW_H: f32 = 32.;
const CANCEL: &str = "cancel";

#[derive(Clone)]
struct Entry {
    name: String,
    /// `FileType` with directories as 1; 1..=3 are folders, links to them and drives.
    kind: i32,
    time: u64,
    size: u64,
}

impl Entry {
    fn from_proto(entry: &FileEntry) -> Self {
        let kind = entry.entry_type.value();
        Self {
            name: entry.name.clone(),
            kind: if kind == 0 { 1 } else { kind },
            time: entry.modified_time,
            size: entry.size,
        }
    }

    fn is_folder(&self) -> bool {
        self.kind <= 3
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SortBy {
    Name,
    Modified,
    Size,
}

struct Pane {
    path: String,
    entries: Vec<Entry>,
    history: Vec<String>,
    show_hidden: bool,
    selected: HashSet<String>,
    anchor: Option<usize>,
    input: Entity<InputState>,
    sort: SortBy,
    ascending: bool,
    scroll: UniformListScrollHandle,
}

impl Pane {
    fn has_parent(&self) -> bool {
        !self.path.is_empty() && self.path != "/"
    }

    fn rows(&self) -> usize {
        self.entries.len() + usize::from(self.has_parent())
    }

    /// None is the ".." row.
    fn entry(&self, row: usize) -> Option<&Entry> {
        let offset = usize::from(self.has_parent());
        row.checked_sub(offset).and_then(|i| self.entries.get(i))
    }

    fn sort(&mut self) {
        let (by, ascending) = (self.sort, self.ascending);
        self.entries.sort_by(|a, b| {
            b.is_folder().cmp(&a.is_folder()).then_with(|| {
                let order = match by {
                    SortBy::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    SortBy::Modified => a.time.cmp(&b.time),
                    SortBy::Size => a.size.cmp(&b.size),
                };
                if ascending { order } else { order.reverse() }
            })
        });
    }
}

#[derive(Clone, Copy, PartialEq)]
enum JobKind {
    Transfer,
    DelDir,
    DelFile,
}

struct Job {
    kind: JobKind,
    id: i32,
    path: String,
    is_remote: bool,
    /// A job restored from the last session that waits for the play button.
    is_last: bool,
    file_num: i32,
    num_entries: Option<i32>,
    total_size: f64,
    finished_size: f64,
    speed: f64,
    finished: bool,
    err: Option<String>,
    conflict_batch: Option<u32>,
    confirmed: bool,
    no_confirm: bool,
}

impl Job {
    fn new(kind: JobKind, id: i32, path: String, is_remote: bool) -> Self {
        Self {
            kind,
            id,
            path,
            is_remote,
            is_last: false,
            file_num: -1,
            num_entries: None,
            total_size: 0.,
            finished_size: 0.,
            speed: 0.,
            finished: false,
            err: None,
            conflict_batch: None,
            confirmed: false,
            no_confirm: false,
        }
    }

    /// `getStatus` in src/ui/file_transfer.tis.
    fn status(&self) -> String {
        let err = self.err.as_deref();
        if self.kind == JobKind::DelFile {
            match err {
                Some(CANCEL) => return translate("Cancel"),
                None if self.finished => return translate("Finished"),
                _ => return translate("Waiting"),
            }
        }
        if err == Some(CANCEL) {
            return translate("Cancel");
        }
        let Some(n) = self.num_entries else {
            return translate("Waiting");
        };
        let i = (self.file_num + 1).min(n);
        let mut out = format!("{i} / {n} {}", translate("files"));
        if self.total_size > 0. {
            let done = size_text(0, self.finished_size);
            let sep = if done.is_empty() { "" } else { " / " };
            out += &format!(", {done}{sep}{}", size_text(0, self.total_size));
        }
        let percent = if self.finished || self.total_size == 0. {
            100
        } else {
            (100. * self.finished_size / self.total_size) as i64
        };
        if percent > 0 {
            out += &format!(", {percent}%");
        }
        if self.finished {
            let word = if err == Some("skipped") { "Skipped" } else { "Finished" };
            out = format!("{} {out}", translate(word));
        }
        if self.speed > 0. {
            out += &format!(", {}/s", size_text(0, self.speed));
        }
        out
    }
}

/// `getSize` in src/ui/file_transfer.tis.
fn size_text(kind: i32, size: f64) -> String {
    if size <= 0. {
        return if kind <= 3 { String::new() } else { "0B".to_owned() };
    }
    let fixed = |v: f64| {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    const K: f64 = 1024.;
    if size < K {
        format!("{}B", size as u64)
    } else if size < K * K {
        format!("{}K", fixed(size / K))
    } else if size < K * K * K {
        format!("{}M", fixed(size / (K * K)))
    } else {
        format!("{}G", fixed(size / (K * K * K)))
    }
}

fn time_text(secs: u64) -> String {
    use hbb_common::chrono::{Local, TimeZone};
    if secs == 0 {
        return String::new();
    }
    Local
        .timestamp_opt(secs as i64, 0)
        .single()
        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

/// The choice in a skip / overwrite box: None for Cancel, else (skip, remember).
type Choice = Option<(bool, bool)>;

pub(crate) struct FileTransfer {
    session: GpuiSession,
    panes: [Pane; 2],
    jobs: Vec<Job>,
    next_batch: u32,
    remembered: HashMap<u32, bool>,
    deleting_single: HashSet<i32>,
    create_dir_jobs: HashMap<i32, bool>,
    remote_home: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl FileTransfer {
    pub fn new(session: GpuiSession, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pane = |is_remote: bool, window: &mut Window, cx: &mut Context<Self>| {
            let key = if is_remote { "remote_show_hidden" } else { "local_show_hidden" };
            Pane {
                path: String::new(),
                entries: Vec::new(),
                history: Vec::new(),
                show_hidden: !session.get_option(key.to_owned()).is_empty(),
                selected: HashSet::new(),
                anchor: None,
                input: cx.new(|cx| InputState::new(window, cx)),
                sort: SortBy::Name,
                ascending: true,
                scroll: UniformListScrollHandle::new(),
            }
        };
        let panes = [pane(false, window, cx), pane(true, window, cx)];
        let subscriptions = (0..2)
            .map(|side| {
                cx.subscribe_in(&panes[side].input, window, move |this, input, event, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        let path = input.read(cx).value().trim().to_owned();
                        this.goto(side, path, true, window, cx);
                    }
                })
            })
            .collect();
        let mut this = Self {
            session,
            panes,
            jobs: Vec::new(),
            next_batch: 1,
            remembered: HashMap::new(),
            deleting_single: HashSet::new(),
            create_dir_jobs: HashMap::new(),
            remote_home: None,
            _subscriptions: subscriptions,
        };
        let saved = this.session.get_option("local_dir".to_owned());
        if saved.is_empty() || !this.read_local(saved, window, cx) {
            let home = this.session.get_home_dir();
            this.read_local(home, window, cx);
        }
        this
    }

    /// What the window keeps for next time (`save_file_transfer_close_state`).
    pub fn close_state(&self) -> Vec<(&'static str, String)> {
        let hidden = |pane: &Pane| if pane.show_hidden { "Y" } else { "" }.to_owned();
        vec![
            ("local_dir", self.panes[LOCAL].path.clone()),
            ("local_show_hidden", hidden(&self.panes[LOCAL])),
            ("remote_dir", self.panes[REMOTE].path.clone()),
            ("remote_show_hidden", hidden(&self.panes[REMOTE])),
        ]
    }

    fn sep(&self, is_remote: bool) -> &'static str {
        self.session.get_path_sep(is_remote)
    }

    fn side(is_remote: bool) -> usize {
        if is_remote { REMOTE } else { LOCAL }
    }

    fn read_local(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let show_hidden = self.panes[LOCAL].show_hidden;
        match fs::read_dir(&fs::get_path(&path), show_hidden) {
            Ok(dir) => {
                let entries = dir.entries.iter().map(Entry::from_proto).collect();
                self.set_listing(LOCAL, path, entries, window, cx);
                true
            }
            Err(_) => false,
        }
    }

    fn set_listing(
        &mut self,
        side: usize,
        path: String,
        entries: Vec<Entry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if path.is_empty() {
            return;
        }
        if side == REMOTE && self.remote_home.is_none() {
            self.remote_home = Some(path.clone());
        }
        let pane = &mut self.panes[side];
        if pane.path != path {
            pane.selected.clear();
            pane.anchor = None;
        }
        pane.path = path.clone();
        pane.entries = entries;
        pane.sort();
        let names: HashSet<&str> = pane.entries.iter().map(|e| e.name.as_str()).collect();
        pane.selected.retain(|name| names.contains(name.as_str()));
        pane.input.update(cx, |state, cx| state.set_value(path, window, cx));
        cx.notify();
    }

    fn goto(&mut self, side: usize, mut path: String, push: bool, window: &mut Window, cx: &mut Context<Self>) {
        if path.is_empty() {
            return;
        }
        let is_remote = side == REMOTE;
        if self.sep(is_remote) == "\\" && path.len() == 2 {
            path.push('\\');
        }
        if push {
            let pane = &mut self.panes[side];
            if !pane.path.is_empty() && pane.history.last() != Some(&pane.path) {
                pane.history.push(pane.path.clone());
            }
        }
        if is_remote {
            self.session.read_remote_dir(path, self.panes[side].show_hidden);
        } else if !self.read_local(path.clone(), window, cx) {
            show_error(window, cx, "Failed", &format!("无法打开 {path}"));
        }
    }

    fn refresh_dir(&mut self, is_remote: bool, window: &mut Window, cx: &mut Context<Self>) {
        let side = Self::side(is_remote);
        let path = self.panes[side].path.clone();
        self.goto(side, path, false, window, cx);
    }

    fn parent_path(&self, is_remote: bool, path: &str) -> String {
        let sep = self.sep(is_remote);
        // A drive root such as "C:\" goes up to the list of drives.
        if sep == "\\" && path.len() <= 3 && path.ends_with(":\\") {
            return "/".to_owned();
        }
        match path.rfind(sep) {
            Some(i) if i > 0 => path[..i].to_owned(),
            _ => "/".to_owned(),
        }
    }

    fn file_name<'a>(&self, is_remote: bool, path: &'a str) -> &'a str {
        let sep = self.sep(is_remote);
        path.rfind(sep).map_or(path, |i| &path[i + sep.len()..])
    }

    fn join_path(&self, side: usize, name: &str) -> String {
        let sep = self.sep(side == REMOTE);
        let path = &self.panes[side].path;
        if path == "/" {
            return if sep == "/" { format!("/{name}") } else { name.to_owned() };
        }
        let glue = if path.ends_with(sep) { "" } else { sep };
        format!("{path}{glue}{name}")
    }

    /// The selected rows as (path, kind), without "..".
    fn selection(&self, side: usize) -> Vec<(String, i32)> {
        let pane = &self.panes[side];
        pane.entries
            .iter()
            .filter(|e| pane.selected.contains(&e.name))
            .map(|e| (self.join_path(side, &e.name), e.kind))
            .collect()
    }

    fn reset_selection(&mut self, is_remote: bool) {
        let pane = &mut self.panes[Self::side(is_remote)];
        pane.selected.clear();
        pane.anchor = None;
    }

    fn job(&mut self, id: i32) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|job| job.id == id)
    }

    pub fn handle(&mut self, event: FileEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FileEvent::Folder { id, path, entries } => {
                if id > 0 {
                    let total: u64 = entries.iter().map(|e| e.size).sum();
                    if let Some(job) = self.job(id) {
                        job.file_num = -1;
                        job.total_size = total as f64;
                        job.num_entries = Some(entries.len() as i32);
                        self.update_job_status(id, -1, None, 0., 0., window, cx);
                    }
                } else {
                    let entries = entries.iter().map(Entry::from_proto).collect();
                    self.set_listing(REMOTE, path, entries, window, cx);
                }
            }
            FileEvent::Progress {
                id,
                file_num,
                speed,
                finished_size,
            } => self.update_job_status(id, file_num, None, speed, finished_size, window, cx),
            FileEvent::Done { id, file_num } => self.job_done(id, file_num, window, cx),
            FileEvent::Error { id, err, file_num } => {
                if self.deleting_single.contains(&id) {
                    show_error(window, cx, "Delete File", &err);
                    return;
                }
                if self.create_dir_jobs.contains_key(&id) {
                    show_error(window, cx, "Create Folder", &err);
                    return;
                }
                if file_num < 0 {
                    show_error(window, cx, "Failed", &err);
                }
                self.update_job_status(id, file_num, Some(err), 0., 0., window, cx);
            }
            FileEvent::ClearAll => {
                self.jobs.clear();
                self.next_batch = 1;
                self.remembered.clear();
            }
            FileEvent::LoadLastJob {
                id,
                path,
                to,
                file_num,
                show_hidden,
                is_remote,
                auto_start,
            } => {
                let mut job = Job::new(JobKind::Transfer, id, path.clone(), is_remote);
                job.is_last = true;
                job.file_num = file_num;
                job.conflict_batch = Some(self.new_batch());
                self.jobs.push(job);
                self.session.update_next_job_id(id + 1);
                self.session
                    .add_job(id, 0, path, to, file_num, show_hidden, is_remote);
                if auto_start {
                    self.continue_job(id);
                }
            }
            FileEvent::ConfirmDelete { id, i, name } => self.confirm_delete_files(id, i, name, window, cx),
            FileEvent::Override {
                id,
                file_num,
                to,
                is_upload,
                is_identical,
            } => self.override_file_confirm(id, file_num, to, is_upload, is_identical, window, cx),
            FileEvent::UpdateList => {}
        }
        cx.notify();
    }

    fn job_done(&mut self, id: i32, file_num: i32, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(&is_remote) = self.create_dir_jobs.get(&id) {
            self.refresh_dir(is_remote, window, cx);
            return;
        }
        self.update_job_status(id, file_num, None, 0., 0., window, cx);
    }

    fn new_batch(&mut self) -> u32 {
        let batch = self.next_batch;
        self.next_batch += 1;
        batch
    }

    /// `updateJobStatus` in src/ui/file_transfer.tis.
    #[allow(clippy::too_many_arguments)]
    fn update_job_status(
        &mut self,
        id: i32,
        file_num: i32,
        err: Option<String>,
        speed: f64,
        finished_size: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.session.clone();
        let Some(job) = self.job(id) else {
            return;
        };
        if job.finished && job.err.as_deref() == Some(CANCEL) {
            return;
        }
        if job.kind == JobKind::DelFile {
            job.finished = true;
            job.err = err;
            let is_remote = job.is_remote;
            self.refresh_dir(is_remote, window, cx);
            return;
        }
        if file_num < job.file_num {
            return;
        }
        job.file_num = file_num;
        let n = job.num_entries.unwrap_or(0);
        let stopped = matches!(err.as_deref(), Some(CANCEL | "skipped"));
        job.finished = file_num >= n - 1 || stopped;
        job.finished_size = finished_size;
        job.speed = speed;
        let failed = err.is_some();
        job.err = err;
        let (kind, finished, is_remote, path, no_confirm) =
            (job.kind, job.finished, job.is_remote, job.path.clone(), job.no_confirm);
        if kind == JobKind::DelDir {
            if finished {
                if !failed {
                    session.remove_dir(id, path, is_remote);
                    self.refresh_dir(is_remote, window, cx);
                    self.reset_selection(is_remote);
                }
            } else if !no_confirm {
                session.confirm_delete_files(id, file_num + 1);
            }
        } else if finished || file_num == -1 {
            self.refresh_dir(!is_remote, window, cx);
        }
    }

    fn continue_job(&mut self, id: i32) {
        let session = self.session.clone();
        if let Some(job) = self.job(id).filter(|job| job.is_last) {
            job.is_last = false;
            session.resume_job(job.id, job.is_remote);
        }
    }

    fn send(&mut self, side: usize) {
        let is_remote = side == REMOTE;
        let rows = self.selection(side);
        if rows.is_empty() {
            return;
        }
        let other = &self.panes[Self::side(!is_remote)];
        let to_dir = other.path.clone();
        let show_hidden = self.panes[side].show_hidden;
        if to_dir.is_empty() {
            return;
        }
        let batch = self.new_batch();
        let sep = self.sep(!is_remote);
        for (path, _) in rows {
            let glue = if to_dir.ends_with(sep) { "" } else { sep };
            let to = format!("{to_dir}{glue}{}", self.file_name(is_remote, &path));
            let id = self.session.get_next_job_id();
            let mut job = Job::new(JobKind::Transfer, id, path.clone(), is_remote);
            job.conflict_batch = Some(batch);
            self.jobs.push(job);
            self.session
                .send_files(id, 0, path, to, 0, show_hidden, is_remote);
        }
    }

    fn delete(&mut self, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        let is_remote = side == REMOTE;
        let rows = self.selection(side);
        if rows.is_empty() {
            return;
        }
        let sep = self.sep(is_remote);
        for (path, kind) in rows {
            let prefix = format!("{path}{sep}");
            self.panes[side]
                .history
                .retain(|h| !format!("{h}{sep}").contains(&prefix));
            let id = self.session.get_next_job_id();
            let kind = if kind == 1 { JobKind::DelDir } else { JobKind::DelFile };
            self.jobs.push(Job::new(kind, id, path, is_remote));
        }
        self.confirm_delete_polling(is_remote, window, cx);
    }

    /// `confirmDeletePolling`: asks about, or starts, the next unconfirmed deletion.
    fn confirm_delete_polling(&mut self, is_remote: bool, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.clone();
        let next = self
            .jobs
            .iter_mut()
            .find(|job| !job.confirmed && job.kind != JobKind::Transfer);
        if let Some(job) = next {
            job.confirmed = true;
            let (id, path, remote) = (job.id, job.path.clone(), job.is_remote);
            if job.kind == JobKind::DelFile {
                self.confirm_delete(id, path, remote, window, cx);
            } else {
                session.remove_dir_all(id, path, remote, true);
            }
            return;
        }
        self.reset_selection(is_remote);
    }

    fn cancel_delete_polling(&mut self) {
        for job in &mut self.jobs {
            if !job.confirmed && job.kind != JobKind::Transfer {
                job.confirmed = true;
                job.err = Some(CANCEL.to_owned());
            }
        }
    }

    fn confirm_delete(&mut self, id: i32, path: String, is_remote: bool, window: &mut Window, cx: &mut Context<Self>) {
        let lines = vec![translate("Are you sure you want to delete this file?")];
        let shown = path.clone();
        self.ask(window, cx, "Confirm Delete", lines, shown, false, move |this, choice, window, cx| {
            match choice {
                None => {
                    this.update_job_status(id, -1, Some(CANCEL.to_owned()), 0., 0., window, cx);
                    this.cancel_delete_polling();
                }
                Some((true, _)) => {
                    this.update_job_status(id, -1, Some(CANCEL.to_owned()), 0., 0., window, cx);
                    this.confirm_delete_polling(is_remote, window, cx);
                }
                Some((false, _)) => {
                    this.session.remove_file(id, path.clone(), 0, is_remote);
                    this.reset_selection(is_remote);
                    this.deleting_single.insert(id);
                    this.confirm_delete_polling(is_remote, window, cx);
                }
            }
        });
    }

    /// `handler.confirmDeleteFiles`: one file inside a folder being deleted.
    fn confirm_delete_files(&mut self, id: i32, i: i32, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.jobs.iter().find(|job| job.id == id) else {
            return;
        };
        let n = job.num_entries.unwrap_or(0);
        if i >= n {
            return;
        }
        let is_remote = job.is_remote;
        let sep = self.sep(is_remote);
        let mut file_path = job.path.clone();
        if !name.is_empty() {
            file_path = format!("{file_path}{sep}{name}");
        }
        let lines = vec![
            format!("{} #{} / {n} {}.", translate("Deleting"), i + 1, translate("files")),
            translate("Are you sure you want to delete this file?"),
        ];
        let shown = file_path.clone();
        self.ask(window, cx, "Confirm Delete", lines, shown, true, move |this, choice, window, cx| {
            match choice {
                None => {
                    this.update_job_status(id, i - 1, Some(CANCEL.to_owned()), 0., 0., window, cx);
                    this.cancel_delete_polling();
                }
                Some((true, remember)) => {
                    if remember {
                        this.update_job_status(id, i, Some(CANCEL.to_owned()), 0., 0., window, cx);
                    } else {
                        this.job_done(id, i, window, cx);
                    }
                    this.confirm_delete_polling(is_remote, window, cx);
                }
                Some((false, remember)) => {
                    if let Some(job) = this.job(id) {
                        job.no_confirm = remember;
                    }
                    if remember {
                        this.session.set_no_confirm(id);
                        this.confirm_delete_polling(is_remote, window, cx);
                    }
                    this.session.remove_file(id, file_path.clone(), i, is_remote);
                }
            }
            if i + 1 >= n {
                this.confirm_delete_polling(is_remote, window, cx);
            }
        });
    }

    /// `handler.overrideFileConfirm`: the target file exists.
    #[allow(clippy::too_many_arguments)]
    fn override_file_confirm(
        &mut self,
        id: i32,
        file_num: i32,
        to: String,
        is_upload: bool,
        is_identical: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(job) = self.job(id).filter(|job| !job.finished) else {
            return;
        };
        let batch = job.conflict_batch;
        if let Some(&is_override) = batch.and_then(|b| self.remembered.get(&b)) {
            let mut session = self.session.clone();
            session.set_write_override(id, file_num, is_override, true, is_upload);
            return;
        }
        let mut lines = vec![
            format!("{} {}.", translate("Overwrite"), translate("files")),
            translate("This file exists, skip or overwrite this file?"),
        ];
        if is_identical {
            lines.push(translate("identical_file_tip"));
        }
        self.ask(window, cx, "Confirm Write Strategy", lines, to, true, move |this, choice, window, cx| {
            if !this.job(id).is_some_and(|job| !job.finished) {
                return;
            }
            let Some((skip, remember)) = choice else {
                this.cancel_conflict_batch(id, window, cx);
                return;
            };
            let is_override = !skip;
            if remember {
                if let Some(batch) = batch {
                    this.remembered.insert(batch, is_override);
                }
            }
            let mut session = this.session.clone();
            session.set_write_override(id, file_num, is_override, remember, is_upload);
        });
    }

    fn cancel_conflict_batch(&mut self, id: i32, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.clone();
        let Some(job) = self.job(id) else {
            return;
        };
        let (batch, is_remote) = (job.conflict_batch, job.is_remote);
        match batch {
            None => {
                job.finished = true;
                job.err = Some(CANCEL.to_owned());
                session.cancel_job(id);
            }
            Some(batch) => {
                self.remembered.remove(&batch);
                for job in &mut self.jobs {
                    if job.conflict_batch == Some(batch) && !job.finished {
                        job.finished = true;
                        job.err = Some(CANCEL.to_owned());
                        session.cancel_job(job.id);
                    }
                }
            }
        }
        self.refresh_dir(!is_remote, window, cx);
    }

    fn cancel_job(&mut self, id: i32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.jobs.iter().position(|job| job.id == id) else {
            return;
        };
        self.session.cancel_job(id);
        let job = self.jobs.remove(i);
        let is_remote = if job.kind == JobKind::DelDir { job.is_remote } else { !job.is_remote };
        self.refresh_dir(is_remote, window, cx);
    }

    fn new_folder(&mut self, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx));
        let this = cx.weak_entity();
        let ok: Rc<dyn Fn(&mut Window, &mut App) -> bool> = {
            let input = input.clone();
            Rc::new(move |window, cx| {
                let name = input.read(cx).value().trim().to_owned();
                if name.is_empty() {
                    return true;
                }
                this.update(cx, |this, cx| {
                    let is_remote = side == REMOTE;
                    if name.contains(this.sep(is_remote)) {
                        // This dialog closes first.
                        window.defer(cx, |window, cx| {
                            show_error(window, cx, "Create Folder", "Invalid folder name")
                        });
                        return;
                    }
                    let path = this.join_path(side, &name);
                    let id = this.session.get_next_job_id();
                    this.session.create_dir(id, path, is_remote);
                    this.create_dir_jobs.insert(id, is_remote);
                })
                .ok();
                true
            })
        };
        let field = input.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let dialog = dialog.text_size(px(14.));
            let ok = ok.clone();
            let enter = ok.clone();
            dialog
                .title(translate("Create Folder"))
                .w(px(420.))
                .child(
                    v_flex()
                        .gap_2()
                        .py_2()
                        .child(format!("{}:", translate("Please enter the folder name")))
                        .child(Input::new(&field)),
                )
                .footer(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("folder-cancel")
                                .outline()
                                .label(translate("Cancel"))
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(Button::new("folder-ok").primary().label(translate("OK")).on_click(
                            move |_, window, cx| {
                                if ok(window, cx) {
                                    window.close_dialog(cx);
                                }
                            },
                        )),
                )
                .on_ok(move |_, window, cx| enter(window, cx))
        });
        input.update(cx, |state, cx| state.focus(window, cx));
    }

    /// The skip / overwrite box of src/ui/msgbox.tis (`custom-skip`). Esc and the close
    /// button count as Cancel.
    #[allow(clippy::too_many_arguments)]
    fn ask(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        title: &'static str,
        lines: Vec<String>,
        target: String,
        with_remember: bool,
        on_choice: impl Fn(&mut Self, Choice, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let this = cx.weak_entity();
        let remember = Rc::new(std::cell::Cell::new(false));
        let answer: Rc<dyn Fn(Choice, &mut Window, &mut App)> = Rc::new(move |choice, window, cx| {
            this.update(cx, |this, cx| {
                on_choice(this, choice, window, cx);
                cx.notify();
            })
            .ok();
        });
        window.close_all_dialogs(cx);
        window.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog.text_size(px(14.));
            let pick = |skip: bool| {
                let (answer, remember) = (answer.clone(), remember.clone());
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    window.close_dialog(cx);
                    answer(Some((skip, remember.get())), window, cx);
                }
            };
            let cancel = answer.clone();
            let esc = answer.clone();
            let enter = answer.clone();
            let remember_ok = remember.clone();
            let box_remember = remember.clone();
            dialog
                .title(translate(title))
                .w(px(480.))
                .overlay_closable(false)
                .child(
                    v_flex()
                        .gap_2()
                        .py_2()
                        .children(lines.iter().map(|line| div().child(line.clone())))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(target.clone()),
                        )
                        .when(with_remember, |this| {
                            this.child(
                                Checkbox::new("remember-choice")
                                    .label(translate("Do this for all conflicts"))
                                    .checked(box_remember.get())
                                    .on_click(move |on, window, _| {
                                        box_remember.set(*on);
                                        window.refresh();
                                    }),
                            )
                        }),
                )
                .footer(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("ask-cancel")
                                .outline()
                                .label(translate("Cancel"))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    cancel(None, window, cx);
                                }),
                        )
                        .child(
                            Button::new("ask-skip")
                                .outline()
                                .label(translate("Skip"))
                                .on_click(pick(true)),
                        )
                        .child(
                            Button::new("ask-ok")
                                .primary()
                                .label(translate("OK"))
                                .on_click(pick(false)),
                        ),
                )
                .on_ok(move |_, window, cx| {
                    enter(Some((false, remember_ok.get())), window, cx);
                    true
                })
                .on_cancel(move |_, window, cx| {
                    esc(None, window, cx);
                    true
                })
        });
    }

    fn select_row(&mut self, side: usize, row: usize, event: &ClickEvent) {
        let pane = &mut self.panes[side];
        let Some(name) = pane.entry(row).map(|e| e.name.clone()) else {
            pane.selected.clear();
            pane.anchor = Some(row);
            return;
        };
        let modifiers = event.modifiers();
        let toggle = modifiers.control || modifiers.platform;
        if modifiers.shift {
            if let Some(anchor) = pane.anchor {
                let (from, to) = (anchor.min(row), anchor.max(row));
                let names: Vec<String> =
                    (from..=to).filter_map(|r| pane.entry(r).map(|e| e.name.clone())).collect();
                if !toggle {
                    pane.selected.clear();
                }
                pane.selected.extend(names);
                return;
            }
        }
        if toggle {
            if !pane.selected.remove(&name) {
                pane.selected.insert(name);
            }
        } else {
            pane.selected.clear();
            pane.selected.insert(name);
        }
        pane.anchor = Some(row);
    }

    fn open_row(&mut self, side: usize, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let is_remote = side == REMOTE;
        let path = match self.panes[side].entry(row) {
            None => self.parent_path(is_remote, &self.panes[side].path),
            Some(entry) if entry.is_folder() => self.join_path(side, &entry.name),
            Some(_) => return,
        };
        self.reset_selection(is_remote);
        self.goto(side, path, true, window, cx);
    }

    fn render_rows(&mut self, side: usize, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = Palette::get(cx.theme().mode.is_dark());
        let pane = &self.panes[side];
        range
            .map(|row| {
                let entry = pane.entry(row);
                let selected = entry.is_some_and(|e| pane.selected.contains(&e.name));
                let (name, icon, time, size) = match entry {
                    None => ("..".to_owned(), icons::FOLDER, String::new(), String::new()),
                    Some(e) => (
                        e.name.clone(),
                        if e.is_folder() { icons::FOLDER } else { icons::FILE },
                        time_text(e.time),
                        size_text(e.kind, e.size as f64),
                    ),
                };
                h_flex()
                    .id(("file-row", side * 1_000_000 + row))
                    .w_full()
                    .h(px(ROW_H))
                    .px_2()
                    .gap_2()
                    .text_size(px(13.))
                    .when(selected, |this| this.bg(p.menu_hover))
                    .when(!selected, |this| this.hover(|s| s.bg(p.soft)))
                    .child(
                        path_icon(icon)
                            .size(px(15.))
                            .text_color(if entry.is_none_or(|e| e.is_folder()) { p.accent } else { p.lighter_text }),
                    )
                    // In a narrow pane the time column gives way, so names stay readable.
                    .child(div().flex_1().min_w(px(NAME_MIN_W)).truncate().child(name))
                    .child(div().w(px(132.)).text_color(p.lighter_text).font_features(super::tabular_nums()).truncate().child(time))
                    .child(div().w(px(72.)).text_color(p.lighter_text).font_features(super::tabular_nums()).text_right().child(size))
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if event.click_count() >= 2 {
                            this.open_row(side, row, window, cx);
                        } else {
                            this.select_row(side, row, event);
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }

    fn render_pane(&self, side: usize, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let pane = &self.panes[side];
        let is_remote = side == REMOTE;
        let tool = |id: &'static str, icon: &'static str, tip: String| {
            Button::new((id, side)).ghost().small().icon(path_icon(icon)).tooltip(tip)
        };
        let title = if is_remote { "远程" } else { "本地" };
        let send = Button::new(("send", side))
            .primary()
            .small()
            .label(translate(if is_remote { "Receive" } else { "Send" }))
            .icon(path_icon(if is_remote { icons::BACK } else { icons::FORWARD }))
            .disabled(pane.selected.is_empty())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(side);
                cx.notify();
            }));
        let ops = h_flex()
            .gap_1()
            .child(
                tool("new-folder", icons::FOLDER_PLUS, translate("Create Folder"))
                    .on_click(cx.listener(move |this, _, window, cx| this.new_folder(side, window, cx))),
            )
            .child(
                tool("delete", icons::TRASH, translate("Delete"))
                    .disabled(pane.selected.is_empty())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.delete(side, window, cx);
                        cx.notify();
                    })),
            )
            .child(
                tool("hidden", if pane.show_hidden { icons::EYE } else { icons::EYE_OFF }, translate("Show Hidden Files"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let show = !this.panes[side].show_hidden;
                        this.panes[side].show_hidden = show;
                        this.refresh_dir(side == REMOTE, window, cx);
                    })),
            );
        let header_cell = |label: &'static str, by: SortBy| {
            let active = pane.sort == by;
            let arrow = if active { if pane.ascending { " ↑" } else { " ↓" } } else { "" };
            div()
                .id((label, side))
                .cursor_pointer()
                .child(format!("{}{arrow}", translate(label)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let pane = &mut this.panes[side];
                    if pane.sort == by {
                        pane.ascending = !pane.ascending;
                    } else {
                        pane.sort = by;
                        pane.ascending = true;
                    }
                    pane.sort();
                    cx.notify();
                }))
        };
        let heading = h_flex()
            .px_3()
            .py_2()
            .gap_2()
            .border_b_1()
            .border_color(p.border)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().flex_1());
        let heading = if is_remote {
            heading.child(send).child(ops)
        } else {
            heading.child(ops).child(send)
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .rounded(px(10.))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .overflow_hidden()
            .child(heading)
            .child(
                h_flex()
                    .px_2()
                    .py_1p5()
                    .gap_1()
                    .child(
                        tool("home", icons::HOME, translate("Home"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let path = if side == REMOTE {
                                    this.remote_home.clone().unwrap_or_default()
                                } else {
                                    this.session.get_home_dir()
                                };
                                if !path.is_empty() && path != this.panes[side].path {
                                    this.goto(side, path, true, window, cx);
                                }
                            })),
                    )
                    .child(
                        tool("back", icons::BACK, translate("Back"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(path) = this.panes[side].history.pop() {
                                    this.goto(side, path, false, window, cx);
                                }
                            })),
                    )
                    .child(
                        tool("up", icons::UP, translate("Parent folder"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let path = this.panes[side].path.clone();
                                if path.is_empty() || path == "/" {
                                    return;
                                }
                                let parent = this.parent_path(side == REMOTE, &path);
                                this.goto(side, parent, true, window, cx);
                            })),
                    )
                    .child(div().flex_1().child(Input::new(&pane.input).small()))
                    .child(
                        tool("refresh", icons::REFRESH, translate("Refresh"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.refresh_dir(side == REMOTE, window, cx);
                            })),
                    ),
            )
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_2()
                    .border_t_1()
                    .border_b_1()
                    .border_color(p.border)
                    .bg(p.gray_bg)
                    .text_size(px(12.))
                    .text_color(p.light_text)
                    .child(div().w(px(15.)))
                    .child(div().flex_1().min_w(px(NAME_MIN_W)).child(header_cell("Name", SortBy::Name)))
                    .child(div().w(px(132.)).min_w_0().overflow_hidden().child(header_cell("Modified", SortBy::Modified)))
                    .child(div().w(px(72.)).flex().justify_end().child(header_cell("Size", SortBy::Size))),
            )
            .child(
                uniform_list(
                    ("files", side),
                    pane.rows(),
                    cx.processor(move |this, range, _, cx| this.render_rows(side, range, cx)),
                )
                .track_scroll(&pane.scroll)
                .flex_1()
                .min_h_0(),
            )
    }

    fn render_jobs(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w(px(280.))
            .flex_shrink_0()
            .rounded(px(10.))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .overflow_hidden()
            .child(
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(p.border)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(translate("Transfer file")),
            )
            .child(
                v_flex()
                    .id("jobs")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(self.jobs.iter().map(|job| {
                        let id = job.id;
                        let icon = match job.kind {
                            JobKind::Transfer if job.is_remote => icons::BACK,
                            JobKind::Transfer => icons::FORWARD,
                            _ => icons::TRASH,
                        };
                        h_flex()
                            .px_3()
                            .py_2()
                            .gap_2()
                            .border_b_1()
                            .border_color(p.border)
                            .child(path_icon(icon).size(px(16.)).text_color(p.accent))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().truncate().text_size(px(13.)).child(job.path.clone()))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(p.lighter_text)
                                            .child(job.status()),
                                    ),
                            )
                            .when(job.is_last, |this| {
                                this.child(
                                    Button::new(("job-continue", id as usize))
                                        .ghost()
                                        .small()
                                        .icon(path_icon(icons::PLAY))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.continue_job(id);
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                Button::new(("job-cancel", id as usize))
                                    .ghost()
                                    .small()
                                    .icon(path_icon(icons::CLOSE))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.cancel_job(id, window, cx);
                                        cx.notify();
                                    })),
                            )
                    })),
            )
    }
}

/// Shown in this page's own window: the session's message box belongs to the remote desktop, whose
/// window may be behind this one.
fn show_error(window: &mut Window, cx: &mut App, title: &str, text: &str) {
    super::dialogs::message(window, cx, &translate(title), &translate(text));
}

impl Render for FileTransfer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(cx.theme().mode.is_dark());
        h_flex()
            .size_full()
            .p_2()
            .gap_2()
            .items_stretch()
            .child(self.render_pane(LOCAL, &p, cx))
            .child(self.render_pane(REMOTE, &p, cx))
            .child(self.render_jobs(&p, cx))
    }
}
