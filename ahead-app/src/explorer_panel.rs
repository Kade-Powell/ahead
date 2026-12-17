//! AHEAD file explorer panel - left sidebar file tree.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dock::{BasePanel, Panel, PanelControl, PanelEvent};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::tree::{TreeEvent, TreeItem, TreeState, tree};
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit_assets::IconName;
use std::{
    collections::{HashMap, HashSet},
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};

use crate::proxy_client::ProxyClient;

pub struct ExplorerPanel {
    pub focus: FocusHandle,
    pub root: String,
    directories: HashMap<String, Arc<Vec<ExplorerEntry>>>,
    scan_task: Option<Task<()>>,
    expand_task: Option<Task<()>>,
    ignore_task: Option<Task<()>>,
    pub status: SharedString,
    git_badges: Arc<HashMap<String, GitStatuses>>,
    git_badge_task: Option<Task<()>>,
    workspace_change_task: Option<Task<()>>,
    ignored_paths: Arc<HashSet<String>>,
    pub mailbox_id: usize,
    pub tree_state: Entity<TreeState>,
    _tree_subscription: Subscription,
    trash_handler: Option<std::rc::Rc<dyn Fn(PathBuf, &mut Window, &mut App)>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExplorerEntry {
    pub name: SharedString,
    pub path: SharedString,
    pub is_dir: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct GitStatuses(u8);

impl GitStatuses {
    const UNTRACKED: u8 = 1 << 0;
    const ADDED: u8 = 1 << 1;
    const MODIFIED: u8 = 1 << 2;
    const DELETED: u8 = 1 << 3;
    const CONFLICT: u8 = 1 << 4;

    fn add_code(&mut self, code: char) {
        self.0 |= match code {
            '?' => Self::UNTRACKED,
            'A' | 'R' | 'C' => Self::ADDED,
            'M' => Self::MODIFIED,
            'D' => Self::DELETED,
            'U' => Self::CONFLICT,
            _ => 0,
        };
    }

    fn contains(self, status: u8) -> bool {
        self.0 & status != 0
    }

    fn display_badge(self) -> Option<char> {
        if self.contains(Self::CONFLICT) {
            Some('!')
        } else if self.contains(Self::UNTRACKED) {
            Some('U')
        } else if self.contains(Self::DELETED) {
            Some('D')
        } else if self.contains(Self::ADDED) {
            Some('A')
        } else if self.contains(Self::MODIFIED) {
            Some('M')
        } else {
            None
        }
    }

    fn colors(self, green: Hsla, yellow: Hsla, red: Hsla) -> Vec<Hsla> {
        let mut colors = Vec::new();
        if self.contains(Self::UNTRACKED) || self.contains(Self::ADDED) {
            colors.push(green);
        }
        if self.contains(Self::MODIFIED) {
            colors.push(yellow);
        }
        if self.contains(Self::DELETED) || self.contains(Self::CONFLICT) {
            colors.push(red);
        }
        colors
    }
}

fn git_badge_map(root: &str) -> std::collections::HashMap<String, GitStatuses> {
    let mut map = std::collections::HashMap::new();
    let root_path = std::path::Path::new(root);
    let out = std::process::Command::new("git")
        .args(["status", "--porcelain", "-uall"])
        .current_dir(root)
        .output();
    let Ok(out) = out else { return map };
    if !out.status.success() {
        return map;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if line.len() < 4 {
            continue;
        }
        let x = line.as_bytes()[0] as char;
        let y = line.as_bytes()[1] as char;
        let raw_path = line[3..].trim();
        let path = raw_path
            .rsplit_once(" -> ")
            .map(|(_, path)| path)
            .unwrap_or(raw_path)
            .trim_matches('"');
        let mut statuses = GitStatuses::default();
        statuses.add_code(x);
        statuses.add_code(y);
        let path = std::path::Path::new(path);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            root_path.join(path)
        };
        record_git_badge(&mut map, root_path, &path, statuses);
    }
    map
}

fn record_git_badge(
    badges: &mut std::collections::HashMap<String, GitStatuses>,
    root: &std::path::Path,
    path: &std::path::Path,
    statuses: GitStatuses,
) {
    let mut current = path.to_path_buf();
    loop {
        let key = current.to_string_lossy().into_owned();
        badges
            .entry(key)
            .and_modify(|existing| existing.0 |= statuses.0)
            .or_insert(statuses);

        if current == root || !current.pop() {
            break;
        }
    }
}

impl ExplorerPanel {
    pub fn new(root: &str, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tree_state = cx.new(|cx| TreeState::new(cx));
        let tree_subscription =
            cx.subscribe(&tree_state, |panel: &mut Self, _, event, cx| {
                if let TreeEvent::Expanded(path) = event {
                    panel.load_directories(vec![path.to_string()], cx);
                }
            });
        let mut panel = Self {
            focus: cx.focus_handle(),
            root: root.to_string(),
            directories: HashMap::new(),
            scan_task: None,
            expand_task: None,
            ignore_task: None,
            status: "Explorer ready".into(),
            git_badges: Arc::default(),
            git_badge_task: None,
            workspace_change_task: None,
            ignored_paths: Arc::default(),
            mailbox_id: cx.entity_id().as_u64() as usize,
            tree_state,
            _tree_subscription: tree_subscription,
            trash_handler: None,
        };
        panel.refresh(cx);
        panel
    }

    pub fn set_trash_handler(
        &mut self,
        handler: impl Fn(PathBuf, &mut Window, &mut App) + 'static,
    ) {
        self.trash_handler = Some(std::rc::Rc::new(handler));
    }

    pub fn watch_workspace_changes(
        &mut self,
        proxy: Arc<ProxyClient>,
        cx: &mut Context<Self>,
    ) {
        let updates = proxy.subscribe_workspace_file_changes();
        let mut generation = proxy.workspace_file_generation();
        self.workspace_change_task = Some(cx.spawn(async move |this, cx| {
            while updates.recv().await.is_ok() {
                let current = proxy.workspace_file_generation();
                if current == generation {
                    continue;
                }
                generation = current;
                if this.update(cx, |panel, cx| panel.refresh(cx)).is_err() {
                    break;
                }
            }
        }));
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.refresh_git_badges(cx);
        let root = self.root.clone();
        let loaded = self.directories.clone();
        self.scan_task = Some(cx.spawn(async move |this, cx| {
            let directories = cx
                .background_spawn(async move {
                    let mut directories = HashMap::new();
                    let mut pending = vec![root.clone()];
                    while let Some(path) = pending.pop() {
                        let entries = read_directory(&path);
                        for entry in &entries {
                            if entry.is_dir
                                && (path == root
                                    || loaded.contains_key(entry.path.as_str()))
                            {
                                pending.push(entry.path.to_string());
                            }
                        }
                        directories.insert(path, Arc::new(entries));
                    }
                    // Changes in unopened subtrees can leave every displayed
                    // directory unchanged. Compare away from the UI thread.
                    (directories != loaded).then_some(directories)
                })
                .await;
            if let Err(error) = this.update(cx, |panel, cx| {
                if let Some(directories) = directories {
                    panel.expand_task = None;
                    panel.directories = directories;
                    panel.rebuild_tree(None, cx);
                }
                panel.refresh_ignored_paths(cx);
            }) {
                log::debug!("Explorer closed during directory scan: {error}");
            }
        }));
    }

    fn load_directories(&mut self, mut paths: Vec<String>, cx: &mut Context<Self>) {
        // Rebuilding after a scan picks up any other folders expanded while
        // it was running. Expand All needs just one scan and one tree update.
        paths.retain(|path| !self.directories.contains_key(path));
        if paths.is_empty() || self.expand_task.is_some() {
            return;
        }
        self.expand_task = Some(cx.spawn(async move |this, cx| {
            let directories = cx
                .background_spawn(async move {
                    paths
                        .into_iter()
                        .map(|path| {
                            let entries = Arc::new(read_directory(&path));
                            (path, entries)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            if let Err(error) = this.update(cx, |panel, cx| {
                panel.expand_task = None;
                panel.directories.extend(directories);
                panel.rebuild_tree(None, cx);
                panel.refresh_ignored_paths(cx);
            }) {
                log::debug!("Explorer closed during expansion: {error}");
            }
        }));
    }

    fn refresh_ignored_paths(&mut self, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let directories: Vec<_> = self.directories.values().cloned().collect();
        self.ignore_task = Some(cx.spawn(async move |this, cx| {
            let ignored = cx
                .background_spawn(async move {
                    git_ignored_paths(Path::new(&root), &directories)
                })
                .await;
            if let Err(error) = this.update(cx, |panel, cx| {
                panel.ignored_paths = Arc::new(ignored);
                cx.notify();
            }) {
                log::debug!("Explorer closed during ignore check: {error}");
            }
        }));
    }

    fn rebuild_tree(&mut self, expansion: Option<bool>, cx: &mut Context<Self>) {
        // Read selection and expansion at commit time: a scan can race a click.
        let (expanded, selected) = tree_state_snapshot(self.tree_state.read(cx));
        let mut missing = Vec::new();
        let items = build_tree_items(
            &self.root,
            &self.directories,
            0,
            expansion,
            &expanded,
            &mut missing,
        );
        self.tree_state.update(cx, |state, cx| {
            state.set_items(items, cx);
            let index = selected.and_then(|id| state.index_of(&id));
            state.set_selected_index(index, cx);
        });
        self.load_directories(missing, cx);
        let count: usize =
            self.directories.values().map(|entries| entries.len()).sum();
        self.status = format!("{count} entries").into();
        cx.notify();
    }

    pub fn refresh_git_badges(&mut self, cx: &mut Context<Self>) {
        let root = self.root.clone();
        self.git_badge_task = Some(cx.spawn(async move |this, cx| {
            let badges = cx
                .background_spawn(async move { git_badge_map(&root) })
                .await;
            if let Err(error) = this.update(cx, |panel, cx| {
                panel.git_badges = Arc::new(badges);
                cx.notify();
            }) {
                eprintln!("Explorer panel closed during Git refresh: {error}");
            }
        }));
    }

    fn set_all_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        self.rebuild_tree(Some(expanded), cx);
    }
}

fn read_directory(dir: &str) -> Vec<ExplorerEntry> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<_> = read
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            if name == ".git" {
                return None;
            }
            let path = entry.path();
            let file_type = entry.file_type().ok()?;
            Some(ExplorerEntry {
                name: name.into(),
                is_dir: file_type.is_dir()
                    || (file_type.is_symlink() && path.is_dir()),
                path: SharedString::new(path.to_string_lossy()),
            })
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries
}

fn build_tree_items(
    dir: &str,
    directories: &HashMap<String, Arc<Vec<ExplorerEntry>>>,
    depth: usize,
    expansion: Option<bool>,
    expanded_paths: &HashMap<String, bool>,
    missing: &mut Vec<String>,
) -> Vec<TreeItem> {
    let Some(entries) = directories.get(dir) else {
        return Vec::new();
    };
    entries
        .iter()
        .map(|entry| {
            let item = TreeItem::new(entry.path.clone(), entry.name.clone());
            if !entry.is_dir {
                return item;
            }
            let expanded = expansion
                .map(|all| all && depth < 2)
                .or_else(|| expanded_paths.get(entry.path.as_str()).copied())
                .unwrap_or(depth == 0);
            let children = match directories.get(entry.path.as_str()) {
                Some(children) if children.is_empty() => vec![
                    TreeItem::new(format!("empty:{}", entry.path), "Empty folder")
                        .disabled(true),
                ],
                Some(_) => build_tree_items(
                    &entry.path,
                    directories,
                    depth + 1,
                    expansion,
                    expanded_paths,
                    missing,
                ),
                None => {
                    if expanded {
                        missing.push(entry.path.to_string());
                    }
                    Vec::new()
                }
            };
            item.folder(true).children(children).expanded(expanded)
        })
        .collect()
}

fn tree_state_snapshot(
    state: &TreeState,
) -> (HashMap<String, bool>, Option<SharedString>) {
    let mut expanded = HashMap::new();
    let mut index = 0;
    while let Some(entry) = state.entry(index) {
        if entry.is_root() {
            record_tree_expansion(entry.item(), &mut expanded);
        }
        index += 1;
    }
    (expanded, state.selected_item().map(|item| item.id.clone()))
}

fn record_tree_expansion(item: &TreeItem, expanded: &mut HashMap<String, bool>) {
    if !item.is_folder() {
        return;
    }
    expanded.insert(item.id.to_string(), item.is_expanded());
    for child in &item.children {
        record_tree_expansion(child, expanded);
    }
}

fn write_ignore_paths(
    writer: impl Write,
    root: &Path,
    directories: &[Arc<Vec<ExplorerEntry>>],
) -> std::io::Result<()> {
    let mut writer = std::io::BufWriter::with_capacity(32 * 1024, writer);
    for entry in directories.iter().flat_map(|entries| entries.iter()) {
        let Ok(relative) = Path::new(entry.path.as_str()).strip_prefix(root) else {
            continue;
        };
        writer.write_all(relative.to_string_lossy().as_bytes())?;
        writer.write_all(&[0])?;
    }
    writer.flush()
}

fn git_ignored_paths(
    root: &std::path::Path,
    directories: &[Arc<Vec<ExplorerEntry>>],
) -> HashSet<String> {
    let Ok(mut child) = std::process::Command::new("git")
        .args(["check-ignore", "--stdin", "-z"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return HashSet::new();
    };

    let Some(stdin) = child.stdin.take() else {
        return HashSet::new();
    };
    // Drain stdout while feeding stdin. A large ignored subtree can fill both pipes.
    let Ok(output) = std::thread::scope(|scope| {
        scope.spawn(move || {
            if let Err(error) = write_ignore_paths(stdin, root, directories) {
                log::debug!("Checking Git ignore rules: {error}");
            }
        });
        child.wait_with_output()
    }) else {
        return HashSet::new();
    };
    output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| {
            root.join(String::from_utf8_lossy(path).as_ref())
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

fn lerp_color(from: Hsla, to: Hsla, amount: f32) -> Hsla {
    Hsla {
        h: from.h + (to.h - from.h) * amount,
        s: from.s + (to.s - from.s) * amount,
        l: from.l + (to.l - from.l) * amount,
        a: from.a + (to.a - from.a) * amount,
    }
}

fn gradient_color(colors: &[Hsla], amount: f32) -> Hsla {
    if colors.len() < 2 {
        return colors.first().copied().unwrap_or_default();
    }
    let scaled = amount.clamp(0., 1.) * (colors.len() - 1) as f32;
    let index = scaled.floor() as usize;
    let next = (index + 1).min(colors.len() - 1);
    lerp_color(colors[index], colors[next], scaled - index as f32)
}

pub(crate) fn relative_path(root: &Path, path: &Path) -> PathBuf {
    path.strip_prefix(root)
        .map(Path::to_path_buf)
        .unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn add_to_gitignore(root: &Path, path: &Path) -> Result<bool, String> {
    let relative = relative_path(root, path);
    if relative.as_os_str().is_empty() || relative == Path::new(".") {
        return Err("The workspace root cannot be added to .gitignore".to_string());
    }
    let mut entry = relative.to_string_lossy().replace('\\', "/");
    if path.is_dir() {
        entry.push('/');
    }
    let ignore_path = root.join(".gitignore");
    let existing = match std::fs::read_to_string(&ignore_path) {
        Ok(existing) => existing,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.to_string()),
    };
    if existing.lines().any(|line| line.trim() == entry) {
        return Ok(false);
    }
    let mut updated = existing;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(&entry);
    updated.push('\n');
    std::fs::write(ignore_path, updated).map_err(|error| error.to_string())?;
    Ok(true)
}

pub(crate) fn duplicate_path(path: &Path) -> Result<PathBuf, String> {
    let parent = path
        .parent()
        .ok_or_else(|| "The file has no parent directory".to_string())?;
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "The file name is not valid UTF-8".to_string())?;
    let extension = path.extension().and_then(|value| value.to_str());
    for index in 1..10_000 {
        let name = match extension {
            Some(extension) => format!("{} copy {}.{}", stem, index, extension),
            None => format!("{} copy {}", stem, index),
        };
        let destination = parent.join(name);
        if destination.exists() {
            continue;
        }
        if path.is_dir() {
            copy_directory(path, &destination)?;
        } else {
            std::fs::copy(path, &destination).map_err(|error| error.to_string())?;
        }
        return Ok(destination);
    }
    Err("Could not find an unused duplicate name".to_string())
}

fn copy_directory(source: &Path, destination: &Path) -> Result<(), String> {
    std::fs::create_dir(destination).map_err(|error| error.to_string())?;
    for entry in std::fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        if source_path.is_dir() {
            copy_directory(&source_path, &destination_path)?;
        } else {
            std::fs::copy(source_path, destination_path)
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn colored_directory_name(
    name: SharedString,
    statuses: GitStatuses,
    fallback: Hsla,
    green: Hsla,
    yellow: Hsla,
    red: Hsla,
) -> impl IntoElement {
    let colors = statuses.colors(green, yellow, red);
    let characters: Vec<char> = name.chars().collect();
    let last_index = characters.len().saturating_sub(1) as f32;
    let mut label = h_flex().gap_0().items_center();
    for (index, character) in characters.into_iter().enumerate() {
        let amount = if last_index == 0. {
            0.
        } else {
            index as f32 / last_index
        };
        label = label.child(
            div()
                .text_size(px(12.))
                .text_color(gradient_color(&colors, amount))
                .when(colors.is_empty(), |label| label.text_color(fallback))
                .child(character.to_string()),
        );
    }
    label
}

impl BasePanel for ExplorerPanel {
    fn panel_name(&self) -> &'static str {
        "ahead_explorer"
    }
}

impl Panel for ExplorerPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Explorer"
    }
    fn zoom_control(&self, _: &App) -> Option<PanelControl> {
        Some(PanelControl::Toolbar)
    }
}

impl EventEmitter<PanelEvent> for ExplorerPanel {}

impl Focusable for ExplorerPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ExplorerPanel {
    fn render(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let text = cx.theme().sidebar_foreground;
        let green = cx.theme().green;
        let yellow = cx.theme().yellow;
        let red = cx.theme().red;
        v_flex()
            .size_full()
            .p_2()
            .gap_1()
            .track_focus(&self.focus)
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_ellipsis_start()
                            .text_size(px(11.))
                            .text_color(muted)
                            .child(self.root.clone()),
                    )
                    .child(
                        Button::new("explorer_refresh")
                            .icon(IconName::RefreshCw)
                            .ghost()
                            .flex_shrink_0()
                            .tooltip("Refresh Files (⌘⇧E)")
                            .on_click(cx.listener(|this: &mut Self, _, _, cx| {
                                this.refresh(cx)
                            })),
                    ),
            )
            .child({
                let explorer = cx.entity();
                let tree_explorer = explorer.clone();
                let badges = self.git_badges.clone();
                let ignored_paths = self.ignored_paths.clone();
                tree(
                    &self.tree_state,
                    move |ix, entry, selected, _window, _cx| {
                        let explorer = tree_explorer.clone();
                        let item = entry.item();
                        let path = item.id.to_string();
                        let is_dir = entry.is_folder();
                        let ignored = ignored_paths.contains(&path);
                        let statuses =
                            badges.get(&path).copied().unwrap_or_default();
                        let badge =
                            (!is_dir).then(|| statuses.display_badge()).flatten();
                        let badge_color = if statuses
                            .contains(GitStatuses::UNTRACKED)
                            || statuses.contains(GitStatuses::ADDED)
                        {
                            green
                        } else if statuses.contains(GitStatuses::DELETED)
                            || statuses.contains(GitStatuses::CONFLICT)
                        {
                            red
                        } else if statuses.contains(GitStatuses::MODIFIED) {
                            yellow
                        } else {
                            muted
                        };
                        let label = if ignored {
                            div()
                                .text_size(px(12.))
                                .text_color(muted)
                                .child(item.label.clone())
                                .into_any_element()
                        } else if is_dir && !entry.is_expanded() {
                            colored_directory_name(
                                item.label.clone(),
                                statuses,
                                text,
                                green,
                                yellow,
                                red,
                            )
                            .into_any_element()
                        } else {
                            div()
                                .text_size(px(12.))
                                .text_color(text)
                                .child(item.label.clone())
                                .into_any_element()
                        };
                        let path_for_click = path.clone();
                        ListItem::new(ix)
                            .selected(selected)
                            .pl(px(12. + entry.depth() as f32 * 16.))
                            .child(
                                h_flex()
                                    .gap_1()
                                    .items_center()
                                    .child(if is_dir {
                                        (if entry.is_expanded() {
                                            IconName::FolderOpen
                                        } else {
                                            IconName::Folder
                                        })
                                        .into_any_element()
                                    } else {
                                        IconName::File.into_any_element()
                                    })
                                    .child(label)
                                    .when(badge.is_some(), |row| {
                                        row.child(
                                            div()
                                                .text_size(px(10.))
                                                .font_weight(
                                                    gpui_kit::FontWeight::BOLD,
                                                )
                                                .text_color(badge_color)
                                                .child(
                                                    badge
                                                        .unwrap_or_default()
                                                        .to_string(),
                                                ),
                                        )
                                    }),
                            )
                            .on_click({
                                let explorer = explorer.clone();
                                move |event, window, cx| {
                                    if !is_dir {
                                        explorer.update(cx, |this, cx| {
                                            if event.click_count() > 1 {
                                                crate::ross::request_open_permanent(
                                                    this.mailbox_id,
                                                    &path_for_click,
                                                );
                                            } else {
                                                crate::ross::request_open(
                                                    this.mailbox_id,
                                                    &path_for_click,
                                                );
                                            }
                                            cx.focus_self(window);
                                        });
                                    }
                                }
                            })
                    },
                )
                .context_menu(
                    move |_ix, entry, menu, window, cx| {
                        let path = entry.item().id.to_string();
                        let is_dir = entry.is_folder();
                        let explorer = explorer.clone();
                        let root = explorer.read(cx).root.clone();
                        let relative = relative_path(Path::new(&root), Path::new(&path))
                            .to_string_lossy()
                            .into_owned();
                        let absolute = path.clone();
                        let reveal_path = path.clone();
                        let ignore_path = path.clone();
                        let duplicate_source = path.clone();
                        let delete_source = path.clone();
                        let mut menu = menu.item(PopupMenuItem::new("Open").on_click(
                            window.listener_for(
                                &explorer,
                                move |this, _, window, cx| {
                                    if !is_dir {
                                        crate::ross::request_open_permanent(
                                            this.mailbox_id,
                                            &path,
                                        );
                                        cx.focus_self(window);
                                    }
                                },
                            ),
                        ));
                        menu = menu
                            .separator()
                            .item(PopupMenuItem::new("Copy Relative Path").on_click(
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        relative.clone(),
                                    ));
                                },
                            ))
                            .item(PopupMenuItem::new("Copy Absolute Path").on_click(
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        absolute.clone(),
                                    ));
                                },
                            ))
                            .item(PopupMenuItem::new("Reveal in File Manager").on_click(
                                move |_, _, cx| {
                                    cx.reveal_path(Path::new(&reveal_path));
                                },
                            ))
                            .item(PopupMenuItem::new("Add to .gitignore").on_click(
                                window.listener_for(
                                    &explorer,
                                    move |this, _, _, cx| {
                                        let status = match add_to_gitignore(
                                            Path::new(&this.root),
                                            Path::new(&ignore_path),
                                        ) {
                                            Ok(true) => "Added to .gitignore".into(),
                                            Ok(false) => "Already in .gitignore".into(),
                                            Err(error) => format!(
                                                "Could not update .gitignore: {error}"
                                            )
                                            .into(),
                                        };
                                        this.status = status;
                                        cx.notify();
                                    },
                                ),
                            ))
                            .item(PopupMenuItem::new("Duplicate").on_click(
                                window.listener_for(
                                    &explorer,
                                    move |this, _, _, cx| {
                                        let status = match duplicate_path(
                                            Path::new(&duplicate_source),
                                        ) {
                                            Ok(destination) => {
                                                format!("Duplicated {}", destination.display())
                                            }
                                            Err(error) => {
                                                format!("Could not duplicate: {error}")
                                            }
                                        };
                                        this.refresh(cx);
                                        this.status = status.into();
                                        cx.notify();
                                    },
                                ),
                            ))
                            .item(PopupMenuItem::new("Move to Trash").on_click(
                                window.listener_for(
                                    &explorer,
                                    move |this, _, window, cx| {
                                        if let Some(handler) = this.trash_handler.clone() {
                                            handler(PathBuf::from(&delete_source), window, cx);
                                        }
                                    },
                                ),
                            ));
                        if is_dir {
                            menu = menu
                                .separator()
                                .item(PopupMenuItem::new("Expand All").on_click(
                                    window.listener_for(&explorer, |this, _, _, cx| {
                                        this.set_all_expanded(true, cx);
                                    }),
                                ))
                                .item(PopupMenuItem::new("Collapse All").on_click(
                                    window.listener_for(&explorer, |this, _, _, cx| {
                                        this.set_all_expanded(false, cx);
                                    }),
                                ));
                        }
                        menu
                    },
                )
            })
            .child(
                div()
                    .pt_1()
                    .text_size(px(10.))
                    .text_color(text)
                    .child(self.status.clone()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{ExplorerPanel, GitStatuses, record_git_badge, relative_path};
    use crate::proxy_client::ProxyClient;
    use ahead_rpc::core::CoreNotification;
    use gpui_kit::TestAppContext;
    use gpui_kit::component::tree::TreeEvent;

    #[test]
    fn tree_rebuild_reuses_directory_path_and_label_storage() {
        let entries: std::sync::Arc<Vec<_>> = std::sync::Arc::new(
            (0..10_000)
                .map(|index| {
                    let name = format!("long-enough-to-need-storage-{index:05}.rs");
                    super::ExplorerEntry {
                        path: format!("/workspace/{name}").into(),
                        name: name.into(),
                        is_dir: false,
                    }
                })
                .collect(),
        );
        let directories = std::collections::HashMap::from([(
            "/workspace".to_string(),
            entries.clone(),
        )]);
        let items = super::build_tree_items(
            "/workspace",
            &directories,
            0,
            None,
            &Default::default(),
            &mut Vec::new(),
        );
        assert_eq!(items.len(), entries.len());
        for (item, entry) in items.iter().zip(entries.iter()) {
            assert_eq!(item.id.as_ptr(), entry.path.as_ptr());
            assert_eq!(item.label.as_ptr(), entry.name.as_ptr());
        }
    }

    #[test]
    fn git_ignore_batches_paths_and_flushes_the_partial_tail() {
        #[derive(Default)]
        struct Sink {
            calls: usize,
            bytes: Vec<u8>,
        }
        impl std::io::Write for Sink {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.calls += 1;
                self.bytes.extend_from_slice(bytes);
                Ok(bytes.len())
            }

            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let root = std::path::Path::new("/workspace");
        let mut expected = Vec::new();
        let entries = (0..10_000)
            .map(|index| {
                let name = format!("file_{index:05}.rs");
                let relative = format!("src/{name}");
                expected.extend_from_slice(relative.as_bytes());
                expected.push(0);
                super::ExplorerEntry {
                    path: root.join(relative).to_string_lossy().into_owned().into(),
                    name: name.into(),
                    is_dir: false,
                }
            })
            .collect();
        let mut sink = Sink::default();
        super::write_ignore_paths(&mut sink, root, &[std::sync::Arc::new(entries)])
            .expect("write git input");
        assert_eq!(sink.bytes, expected);
        assert_eq!(sink.calls, 6);
    }

    #[test]
    fn git_ignore_drains_output_while_streaming_large_directories() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path();
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(root)
                .status()
                .expect("git init")
                .success()
        );
        std::fs::write(root.join(".gitignore"), "*.tmp\n")
            .expect("write ignore rules");
        let entries: Vec<_> = (0..10_000)
            .map(|index| {
                let name = format!("café {index}.tmp");
                super::ExplorerEntry {
                    path: root.join(&name).to_string_lossy().into_owned().into(),
                    name: name.into(),
                    is_dir: false,
                }
            })
            .collect();
        let entries = std::sync::Arc::new(entries);
        let ignored = super::git_ignored_paths(root, std::slice::from_ref(&entries));
        assert_eq!(ignored.len(), entries.len());
        assert!(
            entries
                .iter()
                .all(|entry| ignored.contains(entry.path.as_str()))
        );
    }

    #[gpui_kit::test]
    fn nested_and_empty_directories_remain_expandable(cx: &mut TestAppContext) {
        let workspace = tempfile::tempdir().expect("workspace");
        let assets = workspace.path().join("app/assets");
        let nested = assets.join("images");
        std::fs::create_dir_all(&nested).expect("nested directory");
        std::fs::write(nested.join("logo.svg"), "<svg/>").expect("nested file");
        let empty = assets.join("empty");
        std::fs::create_dir(&empty).expect("empty directory");
        let root = workspace.path().to_string_lossy().into_owned();
        let assets_id = assets.to_string_lossy().into_owned().into();
        let nested_id = nested.to_string_lossy().into_owned().into();
        let empty_id = empty.to_string_lossy().into_owned().into();
        let logo_id = nested
            .join("logo.svg")
            .to_string_lossy()
            .into_owned()
            .into();

        cx.update(gpui_kit::component::init);
        let (panel, cx) =
            cx.add_window_view(|window, cx| ExplorerPanel::new(&root, window, cx));
        cx.run_until_parked();
        panel.update(cx, |panel, cx| {
            panel.tree_state.update(cx, |state, cx| {
                let assets = state
                    .entry(state.index_of(&assets_id).expect("assets entry"))
                    .expect("assets entry");
                assert!(assets.is_folder());
                let item = assets.item().clone().expanded(true);
                cx.emit(TreeEvent::Expanded(item.id));
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let state = panel.read(cx).tree_state.read(cx);
            let nested = state
                .entry(state.index_of(&nested_id).expect("nested entry"))
                .expect("nested entry");
            assert!(nested.is_folder());
            assert!(
                state
                    .entry(state.index_of(&empty_id).expect("empty entry"))
                    .expect("empty entry")
                    .is_folder()
            );
        });
        panel.update(cx, |panel, cx| {
            panel.tree_state.update(cx, |state, cx| {
                let nested = state
                    .entry(state.index_of(&nested_id).expect("nested entry"))
                    .expect("nested entry");
                let item = nested.item().clone().expanded(true);
                cx.emit(TreeEvent::Expanded(item.id));
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let state = panel.read(cx).tree_state.read(cx);
            assert!(state.index_of(&logo_id).is_some());
        });
        panel.update(cx, |panel, cx| {
            panel.load_directories(vec![nested.to_string_lossy().into_owned()], cx);
            assert!(
                panel.expand_task.is_none(),
                "reopening a folder should use the cache"
            );
        });
    }

    #[gpui_kit::test]
    fn external_file_set_changes_refresh_tree_without_resetting_state(
        cx: &mut TestAppContext,
    ) {
        let workspace = tempfile::tempdir().expect("workspace");
        let directory = workspace.path().join("src");
        std::fs::create_dir(&directory).expect("src directory");
        std::fs::write(directory.join("old.rs"), "old\n").expect("old file");
        let keep = workspace.path().join("keep.rs");
        std::fs::write(&keep, "keep\n").expect("selected file");
        let root = workspace.path().to_string_lossy().into_owned();
        let src_id: gpui_kit::SharedString =
            directory.to_string_lossy().into_owned().into();
        let keep_id = keep.to_string_lossy().into_owned().into();
        let proxy = ProxyClient::new_for_test(workspace.path().to_owned());

        cx.update(gpui_kit::component::init);
        let (panel, cx) =
            cx.add_window_view(|window, cx| ExplorerPanel::new(&root, window, cx));
        cx.run_until_parked();
        panel.update(cx, |panel, cx| {
            panel.watch_workspace_changes(proxy.clone(), cx);
            panel.set_all_expanded(false, cx);
            panel.tree_state.update(cx, |state, cx| {
                state.set_selected_index(state.index_of(&keep_id), cx);
            });
        });

        let added = directory.join("new.rs");
        std::fs::write(&added, "new\n").expect("external create");
        proxy.route_core(CoreNotification::WorkspaceFileChange {
            generation: 1,
            paths: Vec::new(),
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let panel = panel.read(cx);
            let state = panel.tree_state.read(cx);
            let src = state
                .entry(state.index_of(&src_id).expect("src after create"))
                .expect("src entry");
            assert!(!src.is_expanded());
            assert!(
                src.item()
                    .children
                    .iter()
                    .any(|item| item.label.as_ref() == "new.rs")
            );
            assert_eq!(state.selected_item().map(|item| &item.id), Some(&keep_id));
        });

        std::fs::remove_file(&added).expect("external remove");
        proxy.route_core(CoreNotification::WorkspaceFileChange {
            generation: 2,
            paths: Vec::new(),
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let panel = panel.read(cx);
            let state = panel.tree_state.read(cx);
            let src = state
                .entry(state.index_of(&src_id).expect("src after remove"))
                .expect("src entry");
            assert!(
                !src.item()
                    .children
                    .iter()
                    .any(|item| item.label.as_ref() == "new.rs")
            );
            assert_eq!(state.selected_item().map(|item| &item.id), Some(&keep_id));
        });

        let directory_snapshot = panel.read_with(cx, |panel, _| {
            panel
                .directories
                .get(&root)
                .expect("root directory")
                .clone()
        });
        panel.update(cx, |panel, _| panel.status = "No tree rebuild".into());
        // A new generation with identical directory contents must not reset
        // the tree's current selection or replace its cached entries.
        proxy.route_core(CoreNotification::WorkspaceFileChange {
            generation: 3,
            paths: Vec::new(),
        });
        cx.run_until_parked();
        panel.read_with(cx, |panel, cx| {
            assert!(std::sync::Arc::ptr_eq(
                &directory_snapshot,
                panel.directories.get(&root).expect("root directory")
            ));
            assert_eq!(panel.status.as_ref(), "No tree rebuild");
            assert_eq!(
                panel
                    .tree_state
                    .read(cx)
                    .selected_item()
                    .map(|item| &item.id),
                Some(&keep_id)
            );
        });
        proxy.route_core(CoreNotification::WorkspaceFileChange {
            generation: 3,
            paths: Vec::new(),
        });
        cx.run_until_parked();
        assert_eq!(
            cx.update(|_, cx| panel.read(cx).status.to_string()),
            "No tree rebuild"
        );
    }

    #[gpui_kit::test]
    fn git_badges_refresh_after_external_edit(cx: &mut TestAppContext) {
        let workspace = tempfile::tempdir().expect("workspace");
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(workspace.path())
                .status()
                .expect("git init")
                .success()
        );
        let root = workspace.path().to_string_lossy().into_owned();
        cx.update(gpui_kit::component::init);
        let (panel, cx) =
            cx.add_window_view(|window, cx| ExplorerPanel::new(&root, window, cx));
        cx.run_until_parked();
        let path = workspace
            .path()
            .join("new.rs")
            .to_string_lossy()
            .into_owned();
        assert!(cx.update(|_, cx| !panel.read(cx).git_badges.contains_key(&path)));

        std::fs::write(&path, "new\n").expect("external edit");
        panel.update(cx, |panel, cx| panel.refresh_git_badges(cx));
        cx.run_until_parked();
        assert_eq!(
            cx.update(|_, cx| panel.read(cx).git_badges.get(&path).copied()),
            Some(GitStatuses(GitStatuses::UNTRACKED))
        );
    }

    #[test]
    fn propagates_strongest_badge_to_directory_ancestors() {
        let root = std::path::Path::new("/workspace");
        let mut badges = std::collections::HashMap::new();

        let mut modified = GitStatuses::default();
        modified.add_code('M');
        let mut untracked = GitStatuses::default();
        untracked.add_code('?');
        record_git_badge(&mut badges, root, &root.join("src/lib.rs"), modified);
        record_git_badge(&mut badges, root, &root.join("src/main.rs"), untracked);

        assert_eq!(badges.get("/workspace/src/lib.rs"), Some(&modified));
        let src_statuses = badges.get("/workspace/src").copied().unwrap_or_default();
        assert!(src_statuses.contains(GitStatuses::MODIFIED));
        assert!(src_statuses.contains(GitStatuses::UNTRACKED));
        assert_eq!(badges.get("/workspace"), Some(&src_statuses));
    }

    #[test]
    fn computes_workspace_relative_paths() {
        assert_eq!(
            relative_path(
                std::path::Path::new("/workspace"),
                std::path::Path::new("/workspace/src/lib.rs"),
            ),
            std::path::PathBuf::from("src/lib.rs")
        );
    }
}
