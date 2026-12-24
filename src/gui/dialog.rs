use crate::gui::theme98::{self, TEXT};
use egui::{pos2, Align2, FontId, Rect, Sense, Ui, Vec2};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    Open,
    SaveWav,
    SavePng,
}

pub struct FileDialog {
    pub kind: DialogKind,
    pub dir: PathBuf,
    pub name: String,
    pub entries: Vec<PathBuf>,
    pub selected: Option<usize>,
    pub scroll: usize,
}

impl FileDialog {
    pub fn open(kind: DialogKind) -> Self {
        let dir = start_dir();
        let mut dialog = Self {
            kind,
            dir,
            name: match kind {
                DialogKind::SaveWav => "sstv-crt.wav".into(),
                DialogKind::SavePng => "sstv-crt.png".into(),
                DialogKind::Open => String::new(),
            },
            entries: Vec::new(),
            selected: None,
            scroll: 0,
        };
        dialog.refresh();
        dialog
    }

    pub fn refresh(&mut self) {
        self.entries.clear();
        self.selected = None;
        self.scroll = 0;
        if let Ok(read) = fs::read_dir(&self.dir) {
            let mut dirs = Vec::new();
            let mut files = Vec::new();
            for entry in read.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if accept(&path, self.kind) {
                    files.push(path);
                }
            }
            dirs.sort();
            files.sort();
            self.entries.extend(dirs);
            self.entries.extend(files);
        }
    }

    pub fn chosen_path(&self) -> PathBuf {
        if self.name.is_empty() {
            self.dir.clone()
        } else {
            self.dir.join(&self.name)
        }
    }
}

fn start_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let home = PathBuf::from(home);
        let pictures = home.join("Pictures");
        if pictures.is_dir() {
            return pictures;
        }
        if home.is_dir() {
            return home;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn accept(path: &Path, kind: DialogKind) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match kind {
        DialogKind::Open => matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "wav"),
        DialogKind::SaveWav => ext == "wav",
        DialogKind::SavePng => ext == "png",
    }
}

pub enum DialogAction {
    None,
    Cancel,
    Confirm(PathBuf),
}

pub fn show(ui: &mut Ui, dialog: &mut FileDialog, fill: egui::Color32) -> DialogAction {
    let screen = ui.max_rect();
    ui.painter()
        .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(80));
    let rect = Rect::from_center_size(screen.center(), Vec2::new(520.0, 380.0));
    theme98::draw_raised_bevel(ui.painter(), rect);
    let title = match dialog.kind {
        DialogKind::Open => "Open picture or WAV",
        DialogKind::SaveWav => "Save WAV",
        DialogKind::SavePng => "Save PNG",
    };
    ui.painter().rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), 22.0)),
        0.0,
        theme98::NAVY,
    );
    ui.painter().text(
        pos2(rect.left() + 8.0, rect.top() + 11.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.0),
        theme98::WHITE,
    );

    let list = Rect::from_min_max(
        pos2(rect.left() + 10.0, rect.top() + 32.0),
        pos2(rect.right() - 28.0, rect.bottom() - 78.0),
    );
    theme98::draw_sunken_grey(ui.painter(), list, theme98::WHITE);

    let up = Rect::from_min_size(
        pos2(rect.left() + 10.0, rect.bottom() - 70.0),
        Vec2::new(54.0, 22.0),
    );
    if theme98::draw_bevel_button(ui, up, "Up", fill).clicked() {
        if let Some(parent) = dialog.dir.parent() {
            dialog.dir = parent.to_path_buf();
            dialog.refresh();
        }
    }
    let home = Rect::from_min_size(
        pos2(rect.left() + 68.0, rect.bottom() - 70.0),
        Vec2::new(54.0, 22.0),
    );
    if theme98::draw_bevel_button(ui, home, "Home", fill).clicked() {
        dialog.dir = start_dir();
        dialog.refresh();
    }

    let row_h = 18.0;
    let visible = ((list.height() - 4.0) / row_h).floor().max(1.0) as usize;
    let max_scroll = dialog.entries.len().saturating_sub(visible);
    if ui.rect_contains_pointer(list) {
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if wheel.abs() > 0.0 {
            let steps = (wheel / 18.0).round() as i32;
            let next = dialog.scroll as i32 - steps;
            dialog.scroll = next.clamp(0, max_scroll as i32) as usize;
        }
    }
    dialog.scroll = dialog.scroll.min(max_scroll);

    let mut action = DialogAction::None;
    let mut enter_dir: Option<PathBuf> = None;
    let start = dialog.scroll;
    let end = (start + visible).min(dialog.entries.len());
    for i in start..end {
        let path = dialog.entries[i].clone();
        let y = list.top() + 2.0 + (i - start) as f32 * row_h;
        let row = Rect::from_min_size(
            pos2(list.left() + 2.0, y),
            Vec2::new(list.width() - 4.0, row_h),
        );
        let response = ui.interact(row, ui.id().with(("file", i)), Sense::click());
        let selected = dialog.selected == Some(i);
        if selected {
            ui.painter().rect_filled(row, 0.0, theme98::NAVY);
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
        let label = if path.is_dir() {
            format!("[{name}]")
        } else {
            name.to_string()
        };
        ui.painter().text(
            pos2(row.left() + 4.0, row.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.0),
            if selected { theme98::WHITE } else { TEXT },
        );
        if response.clicked() {
            dialog.selected = Some(i);
            if path.is_file() {
                dialog.name = name.to_string();
            }
        }
        if response.double_clicked() {
            if path.is_dir() {
                enter_dir = Some(path);
            } else {
                action = DialogAction::Confirm(path);
            }
        }
    }
    if let Some(dir) = enter_dir {
        dialog.dir = dir;
        dialog.refresh();
    }

    let track = Rect::from_min_max(
        pos2(list.right() + 4.0, list.top()),
        pos2(rect.right() - 10.0, list.bottom()),
    );
    theme98::draw_sunken_grey(ui.painter(), track, theme98::HILIGHT);
    if max_scroll > 0 {
        let thumb_h = (track.height() * visible as f32 / dialog.entries.len() as f32).max(16.0);
        let travel = (track.height() - thumb_h).max(1.0);
        let thumb_y = track.top() + travel * dialog.scroll as f32 / max_scroll as f32;
        let thumb = Rect::from_min_size(
            pos2(track.left() + 1.0, thumb_y),
            Vec2::new(track.width() - 2.0, thumb_h),
        );
        theme98::draw_raised_bevel(ui.painter(), thumb);
        let scroll_hit = ui.interact(track, ui.id().with("file-scroll"), Sense::click_and_drag());
        if scroll_hit.dragged() || scroll_hit.clicked() {
            if let Some(pos) = scroll_hit.interact_pointer_pos() {
                let t = ((pos.y - track.top()) / track.height()).clamp(0.0, 1.0);
                dialog.scroll = (t * max_scroll as f32).round() as usize;
            }
        }
    }

    ui.painter().text(
        pos2(rect.left() + 130.0, rect.bottom() - 58.0),
        Align2::LEFT_CENTER,
        dialog.dir.display().to_string(),
        FontId::proportional(11.0),
        TEXT,
    );

    let name_rect = Rect::from_min_size(
        pos2(rect.left() + 10.0, rect.bottom() - 42.0),
        Vec2::new(320.0, 20.0),
    );
    theme98::draw_sunken_grey(ui.painter(), name_rect, theme98::WHITE);
    ui.put(
        name_rect.shrink(2.0),
        egui::TextEdit::singleline(&mut dialog.name).frame(false),
    );

    let ok = Rect::from_min_size(
        pos2(rect.right() - 150.0, rect.bottom() - 32.0),
        Vec2::new(64.0, 22.0),
    );
    let cancel = Rect::from_min_size(
        pos2(rect.right() - 78.0, rect.bottom() - 32.0),
        Vec2::new(64.0, 22.0),
    );
    if theme98::draw_bevel_button(ui, ok, "OK", fill).clicked() {
        if let Some(index) = dialog.selected {
            if let Some(path) = dialog.entries.get(index).cloned() {
                if path.is_dir() {
                    dialog.dir = path;
                    dialog.refresh();
                } else {
                    action = DialogAction::Confirm(path);
                }
            }
        } else {
            let path = dialog.chosen_path();
            if path.is_dir() {
                dialog.dir = path;
                dialog.refresh();
            } else {
                action = DialogAction::Confirm(path);
            }
        }
    }
    if theme98::draw_bevel_button(ui, cancel, "Cancel", fill).clicked() {
        action = DialogAction::Cancel;
    }
    action
}
