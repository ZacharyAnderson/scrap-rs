use anyhow::Result;
use crossterm::{
    event::{KeyCode, KeyEvent, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::prelude::*;

use std::time::{Duration, Instant};

use super::{App, Focus, Mode, PreviewTab, View};
use crate::db;
use crate::llm;
use crate::utils;

pub fn handle_key(
    app: &mut App,
    key: KeyEvent,
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
) -> Result<()> {
    // Preview focus is handled regardless of mode (Notes view only)
    if app.focus == Focus::Preview
        && (app.mode == Mode::Normal || app.mode == Mode::VisualLine)
    {
        return handle_preview(app, key);
    }

    match &app.mode {
        Mode::Normal => handle_normal(app, key, terminal),
        Mode::TagBrowse => handle_tag_browse(app, key),
        Mode::Search => handle_search(app, key),
        Mode::Command => handle_command(app, key, terminal),
        Mode::AddNoteName => handle_add_note_name(app, key),
        Mode::AddNoteTags => handle_add_note_tags(app, key, terminal),
        Mode::EditTagsAdd | Mode::EditTagsRemove => handle_edit_tags(app, key),
        Mode::VisualLine => Ok(()), // Handled by preview focus guard above
        Mode::TodoNormal => handle_todo_normal(app, key),
        Mode::TodoSearch => handle_todo_search(app, key),
        Mode::AddTodoTitle => handle_add_todo_title(app, key),
        Mode::AddTodoPriority => handle_add_todo_priority(app, key),
        Mode::AddTodoTags => handle_add_todo_tags(app, key),
    }
}

fn handle_normal(app: &mut App, key: KeyEvent, terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>) -> Result<()> {
    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('j') | KeyCode::Down => {
            app.move_selection(1);
            clear_summary(app);
            app.preview_scroll = 0;
            app.preview_cursor = 0;
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.move_selection(-1);
            clear_summary(app);
            app.preview_scroll = 0;
            app.preview_cursor = 0;
        }
        KeyCode::Char('/') => {
            app.mode = Mode::Search;
            app.search_query.clear();
            app.apply_filter();
            app.selected = 0;
            app.status_message = None;
        }
        KeyCode::Char(':') => {
            app.mode = Mode::Command;
            app.status_message = None;
        }
        KeyCode::Char('c') => {
            app.input_buffer.clear();
            app.tags_buffer.clear();
            app.mode = Mode::AddNoteName;
        }
        KeyCode::Enter => {
            open_selected_note(app, terminal)?;
        }
        KeyCode::Esc => {
            clear_summary(app);
        }
        KeyCode::Tab => {
            app.focus = Focus::TagPanel;
            app.mode = Mode::TagBrowse;
            app.status_message = None;
            app.visual_anchor = None;
            clear_summary(app);
        }
        KeyCode::Char('T') => {
            app.view = View::Todos;
            app.mode = Mode::TodoNormal;
            app.focus = Focus::NoteList;
            app.refresh_todos()?;
            app.status_message = None;
        }
        _ => {}
    }
    Ok(())
}

fn clear_summary(app: &mut App) {
    app.showing_summary = false;
    app.summary_content = None;
    app.summary_stale = false;
    app.summary_force_regen = false;
}

fn handle_preview(app: &mut App, key: KeyEvent) -> Result<()> {
    let content_len = app.preview_raw_lines().len();
    if content_len == 0 {
        match key.code {
            KeyCode::Char('q') => app.should_quit = true,
            KeyCode::Esc => {
                app.focus = Focus::NoteList;
                app.preview_cursor = 0;
                app.preview_scroll = 0;
                app.pending_g = false;
                if app.view == View::Todos {
                    app.mode = Mode::TodoNormal;
                }
            }
            _ => {}
        }
        return Ok(());
    }

    let half_page = (app.preview_content_height / 2).max(1) as usize;

    // Handle 'gg' sequence
    if app.pending_g {
        app.pending_g = false;
        if key.code == KeyCode::Char('g') {
            app.preview_cursor = 0;
            ensure_cursor_visible(app);
            return Ok(());
        }
    }

    match key.code {
        KeyCode::Char('q') => {
            if app.mode == Mode::VisualLine {
                app.visual_anchor = None;
                app.mode = Mode::Normal;
            } else {
                app.should_quit = true;
            }
        }
        KeyCode::Char('j') | KeyCode::Down => {
            app.preview_cursor = (app.preview_cursor + 1).min(content_len.saturating_sub(1));
            ensure_cursor_visible(app);
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.preview_cursor = app.preview_cursor.saturating_sub(1);
            ensure_cursor_visible(app);
        }
        KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.preview_cursor = (app.preview_cursor + half_page).min(content_len.saturating_sub(1));
            ensure_cursor_visible(app);
        }
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.preview_cursor = app.preview_cursor.saturating_sub(half_page);
            ensure_cursor_visible(app);
        }
        KeyCode::Char('g') => {
            app.pending_g = true;
        }
        KeyCode::Char('G') => {
            app.preview_cursor = content_len.saturating_sub(1);
            ensure_cursor_visible(app);
        }
        KeyCode::Char('V') => {
            if app.mode == Mode::VisualLine {
                app.visual_anchor = None;
                app.mode = Mode::Normal;
            } else {
                app.visual_anchor = Some(app.preview_cursor);
                app.mode = Mode::VisualLine;
            }
        }
        KeyCode::Char('y') if app.mode == Mode::VisualLine => {
            yank_selection(app);
        }
        KeyCode::Tab if app.mode != Mode::VisualLine => {
            match app.preview_tab {
                PreviewTab::Note => {
                    if app.summary_content.is_none() {
                        if let Some(note) = app.selected_note() {
                            if let Ok(Some((summary, stale))) = db::get_summary(&app.conn, note.id) {
                                app.summary_content = Some(summary);
                                app.showing_summary = true;
                                app.summary_stale = stale;
                            }
                        }
                    }
                    if app.summary_content.is_some() {
                        app.preview_tab = PreviewTab::Summary;
                        app.preview_scroll = 0;
                        app.preview_cursor = 0;
                    } else {
                        app.status_message = Some("No summary available. Use :s to generate.".to_string());
                        app.status_expires = Some(Instant::now() + Duration::from_secs(3));
                        app.focus = Focus::NoteList;
                        app.preview_scroll = 0;
                        app.preview_cursor = 0;
                    }
                }
                PreviewTab::Summary => {
                    app.focus = Focus::NoteList;
                    app.preview_tab = PreviewTab::Note;
                    app.preview_scroll = 0;
                    app.preview_cursor = 0;
                }
            }
        }
        KeyCode::Esc => {
            if app.mode == Mode::VisualLine {
                app.visual_anchor = None;
                app.mode = Mode::Normal;
            } else {
                app.focus = Focus::NoteList;
                app.preview_scroll = 0;
                app.preview_cursor = 0;
                app.pending_g = false;
                if app.view == View::Todos {
                    app.mode = Mode::TodoNormal;
                }
            }
        }
        KeyCode::Char(':') => {
            app.visual_anchor = None;
            if app.mode == Mode::VisualLine {
                app.mode = Mode::Normal;
            }
            app.focus = Focus::NoteList;
            app.mode = Mode::Command;
            app.status_message = None;
        }
        _ => {}
    }
    Ok(())
}

/// Scroll the viewport so the cursor line is visible.
fn ensure_cursor_visible(app: &mut App) {
    let scroll = app.preview_scroll as usize;
    let viewport_height = app.preview_content_height as usize;
    let scrolloff: usize = 2;

    if viewport_height == 0 {
        return;
    }

    if app.preview_cursor < scroll + scrolloff {
        app.preview_scroll = app.preview_cursor.saturating_sub(scrolloff) as u16;
    } else if app.preview_cursor >= scroll + viewport_height.saturating_sub(scrolloff) {
        app.preview_scroll = (app.preview_cursor + scrolloff + 1).saturating_sub(viewport_height) as u16;
    }
}

/// Yank the visually selected lines to clipboard and internal register.
fn yank_selection(app: &mut App) {
    let anchor = match app.visual_anchor {
        Some(a) => a,
        None => return,
    };

    let lines = app.preview_raw_lines();
    if lines.is_empty() {
        return;
    }

    let start = anchor.min(app.preview_cursor);
    let end = anchor.max(app.preview_cursor);
    let end = end.min(lines.len().saturating_sub(1));

    let selected_text: String = lines[start..=end].join("\n");
    let line_count = end - start + 1;

    // Store in internal register
    app.yank_register = Some(selected_text.clone());

    // Copy to system clipboard
    match arboard::Clipboard::new() {
        Ok(mut clipboard) => {
            if clipboard.set_text(&selected_text).is_err() {
                app.status_message = Some(format!("{} lines yanked (clipboard unavailable)", line_count));
                app.status_expires = Some(Instant::now() + Duration::from_secs(3));
            } else {
                app.status_message = Some(format!("{} lines yanked", line_count));
                app.status_expires = Some(Instant::now() + Duration::from_secs(3));
            }
        }
        Err(_) => {
            app.status_message = Some(format!("{} lines yanked (clipboard unavailable)", line_count));
            app.status_expires = Some(Instant::now() + Duration::from_secs(3));
        }
    }

    // Exit visual mode
    app.visual_anchor = None;
    app.mode = Mode::Normal;
}

fn handle_tag_browse(app: &mut App, key: KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('j') | KeyCode::Down => app.move_tag_selection(1),
        KeyCode::Char('k') | KeyCode::Up => app.move_tag_selection(-1),
        KeyCode::Enter => {
            if let Some(tag_name) = app.visible_tags.get(app.selected_tag).map(|t| t.name.clone()) {
                if let Some(pos) = app.active_tag_filters.iter().position(|t| t == &tag_name) {
                    app.active_tag_filters.remove(pos);
                } else {
                    app.active_tag_filters.push(tag_name);
                }
                if app.view == View::Todos {
                    app.apply_todo_filter();
                    app.selected_todo = 0;
                } else {
                    app.apply_filter();
                    app.selected = 0;
                }
                if app.active_tag_filters.is_empty() {
                    app.status_message = None;
                } else {
                    app.status_message = Some(format!("Filtered by: {}", app.active_tag_filters.join(", ")));
                }
            }
        }
        KeyCode::Esc => {
            app.active_tag_filters.clear();
            if app.view == View::Todos {
                app.apply_todo_filter();
                app.selected_todo = 0;
                app.focus = Focus::NoteList;
                app.mode = Mode::TodoNormal;
            } else {
                app.apply_filter();
                app.selected = 0;
                app.focus = Focus::NoteList;
                app.mode = Mode::Normal;
            }
            app.status_message = None;
        }
        KeyCode::Tab => {
            if app.view == View::Todos {
                app.focus = Focus::NoteList;
                app.mode = Mode::TodoNormal;
            } else {
                app.focus = Focus::Preview;
                app.mode = Mode::Normal;
                app.preview_scroll = 0;
                app.preview_cursor = 0;
            }
        }
        KeyCode::Char(':') => {
            app.focus = Focus::NoteList;
            app.mode = Mode::Command;
            app.status_message = None;
        }
        _ => {}
    }
    Ok(())
}

fn handle_search(app: &mut App, key: KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Esc => {
            app.search_query.clear();
            app.apply_filter();
            app.selected = 0;
            app.mode = Mode::Normal;
        }
        KeyCode::Enter => {
            app.mode = Mode::Normal;
        }
        KeyCode::Backspace => {
            app.search_query.pop();
            app.apply_filter();
            app.selected = 0;
        }
        KeyCode::Char(c) => {
            app.search_query.push(c);
            app.apply_filter();
            app.selected = 0;
        }
        _ => {}
    }
    Ok(())
}

fn handle_command(
    app: &mut App,
    key: KeyEvent,
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
) -> Result<()> {
    match key.code {
        KeyCode::Esc => {
            app.mode = Mode::Normal;
        }
        KeyCode::Char('o') => {
            app.mode = Mode::Normal;
            open_selected_note(app, terminal)?;
        }
        KeyCode::Char('a') => {
            app.input_buffer.clear();
            app.tags_buffer.clear();
            app.mode = Mode::AddNoteName;
        }
        KeyCode::Char('t') => {
            app.input_buffer.clear();
            app.mode = Mode::EditTagsAdd;
        }
        KeyCode::Char('s') => {
            app.mode = Mode::Normal;
            summarize_selected_note(app)?;
        }
        _ => {}
    }
    Ok(())
}

fn handle_add_note_name(app: &mut App, key: KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Esc => {
            app.mode = Mode::Normal;
        }
        KeyCode::Enter => {
            let name = app.input_buffer.trim().to_string();
            if let Err(e) = utils::validate_name(&name) {
                app.status_message = Some(format!("Invalid name: {}", e));
                return Ok(());
            }
            if let Some(_) = db::get_note(&app.conn, &name)? {
                app.status_message = Some(format!("Note '{}' already exists", name));
                return Ok(());
            }
            app.tags_buffer.clear();
            app.mode = Mode::AddNoteTags;
        }
        KeyCode::Backspace => {
            app.input_buffer.pop();
        }
        KeyCode::Char(c) => {
            app.input_buffer.push(c);
        }
        _ => {}
    }
    Ok(())
}

fn handle_add_note_tags(
    app: &mut App,
    key: KeyEvent,
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
) -> Result<()> {
    match key.code {
        KeyCode::Esc => {
            app.mode = Mode::Normal;
            app.tag_suggestions.clear();
            app.selected_suggestion = 0;
        }
        KeyCode::Tab => {
            if !app.tag_suggestions.is_empty() {
                app.accept_tag_suggestion(&mut app.tags_buffer.clone());
                let mut buf = app.tags_buffer.clone();
                app.accept_tag_suggestion(&mut buf);
                app.tags_buffer = buf;
            }
        }
        KeyCode::Up => {
            app.move_suggestion_selection(-1);
        }
        KeyCode::Down => {
            app.move_suggestion_selection(1);
        }
        KeyCode::Enter => {
            let tags: Vec<String> = app
                .tags_buffer
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            if !tags.is_empty() {
                if let Err(e) = utils::validate_tags(&tags) {
                    app.status_message = Some(format!("Invalid tags: {}", e));
                    return Ok(());
                }
            }
            let name = app.input_buffer.clone();

            disable_raw_mode()?;
            execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
            terminal.show_cursor()?;

            let contents = utils::get_user_input(&name);

            enable_raw_mode()?;
            execute!(terminal.backend_mut(), EnterAlternateScreen)?;
            terminal.hide_cursor()?;
            terminal.clear()?;

            match contents {
                Ok(contents) => {
                    db::insert_note(&app.conn, &name, &contents, &tags)?;
                    app.refresh_notes()?;
                    app.status_message = Some(format!("Note '{}' created", name));
                }
                Err(e) => {
                    app.status_message = Some(format!("Error: {}", e));
                }
            }
            app.mode = Mode::Normal;
            app.tag_suggestions.clear();
            app.selected_suggestion = 0;
        }
        KeyCode::Backspace => {
            app.tags_buffer.pop();
            app.update_tag_suggestions(&app.tags_buffer.clone());
        }
        KeyCode::Char(c) => {
            app.tags_buffer.push(c);
            app.update_tag_suggestions(&app.tags_buffer.clone());
        }
        _ => {}
    }
    Ok(())
}

fn handle_edit_tags(app: &mut App, key: KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Esc => {
            app.mode = Mode::Normal;
            app.tag_suggestions.clear();
            app.selected_suggestion = 0;
        }
        KeyCode::Tab => {
            // If suggestions available, accept; otherwise toggle add/remove
            if !app.tag_suggestions.is_empty() {
                let mut buf = app.input_buffer.clone();
                app.accept_tag_suggestion(&mut buf);
                app.input_buffer = buf;
            } else {
                app.mode = match app.mode {
                    Mode::EditTagsAdd => Mode::EditTagsRemove,
                    _ => Mode::EditTagsAdd,
                };
            }
        }
        KeyCode::Up => {
            app.move_suggestion_selection(-1);
        }
        KeyCode::Down => {
            app.move_suggestion_selection(1);
        }
        KeyCode::Enter => {
            let selected_note = match app.selected_note() {
                Some(n) => n.title.clone(),
                None => {
                    app.status_message = Some("No note selected".to_string());
                    app.mode = Mode::Normal;
                    return Ok(());
                }
            };
            let new_tags: Vec<String> = app
                .input_buffer
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            if new_tags.is_empty() {
                app.status_message = Some("No tags provided".to_string());
                app.mode = Mode::Normal;
                return Ok(());
            }
            if let Err(e) = utils::validate_tags(&new_tags) {
                app.status_message = Some(format!("Invalid tags: {}", e));
                return Ok(());
            }

            let (id, mut existing_tags) = match db::get_tags_and_id(&app.conn, &selected_note)? {
                Some(v) => v,
                None => {
                    app.status_message = Some("Note not found".to_string());
                    app.mode = Mode::Normal;
                    return Ok(());
                }
            };

            let is_add = app.mode == Mode::EditTagsAdd;
            if is_add {
                for tag in &new_tags {
                    if !existing_tags.contains(tag) {
                        existing_tags.push(tag.clone());
                    }
                }
            } else {
                existing_tags.retain(|t| !new_tags.contains(t));
            }

            db::update_tags(&app.conn, id, &existing_tags)?;
            app.refresh_notes()?;
            let action = if is_add { "added to" } else { "removed from" };
            app.status_message = Some(format!("Tags {} '{}'", action, selected_note));
            app.mode = Mode::Normal;
            app.tag_suggestions.clear();
            app.selected_suggestion = 0;
        }
        KeyCode::Backspace => {
            app.input_buffer.pop();
            app.update_tag_suggestions(&app.input_buffer.clone());
        }
        KeyCode::Char(c) => {
            app.input_buffer.push(c);
            app.update_tag_suggestions(&app.input_buffer.clone());
        }
        _ => {}
    }
    Ok(())
}

fn handle_todo_normal(app: &mut App, key: KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('j') | KeyCode::Down => {
            app.move_todo_selection(1);
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.move_todo_selection(-1);
        }
        KeyCode::Char('T') => {
            app.view = View::Notes;
            app.mode = Mode::Normal;
            app.focus = Focus::NoteList;
            app.refresh_notes()?;
            app.status_message = None;
        }
        KeyCode::Char('c') => {
            app.todo_add_title.clear();
            app.todo_add_priority.clear();
            app.tags_buffer.clear();
            app.mode = Mode::AddTodoTitle;
        }
        KeyCode::Enter => {
            if let Some(todo) = app.selected_todo() {
                let id = todo.id;
                let title = todo.title.clone();
                let new_status = if todo.status == "done" { "pending" } else { "done" };
                db::update_todo_status(&app.conn, id, new_status)?;
                app.refresh_todos()?;
                app.status_message = Some(format!("'{}' marked {}", title, new_status));
                app.status_expires = Some(Instant::now() + Duration::from_secs(3));
            }
        }
        KeyCode::Char('d') => {
            if let Some(todo) = app.selected_todo() {
                let title = todo.title.clone();
                if db::delete_todo(&app.conn, &title)? {
                    app.refresh_todos()?;
                    app.status_message = Some(format!("Deleted '{}'", title));
                    app.status_expires = Some(Instant::now() + Duration::from_secs(3));
                }
            }
        }
        KeyCode::Char('/') => {
            app.mode = Mode::TodoSearch;
            app.todo_search_query.clear();
            app.apply_todo_filter();
            app.selected_todo = 0;
            app.status_message = None;
        }
        KeyCode::Tab => {
            app.focus = Focus::TagPanel;
            app.mode = Mode::TagBrowse;
            app.status_message = None;
        }
        _ => {}
    }
    Ok(())
}

fn handle_todo_search(app: &mut App, key: KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Esc => {
            app.todo_search_query.clear();
            app.apply_todo_filter();
            app.selected_todo = 0;
            app.mode = Mode::TodoNormal;
        }
        KeyCode::Enter => {
            app.mode = Mode::TodoNormal;
        }
        KeyCode::Backspace => {
            app.todo_search_query.pop();
            app.apply_todo_filter();
            app.selected_todo = 0;
        }
        KeyCode::Char(c) => {
            app.todo_search_query.push(c);
            app.apply_todo_filter();
            app.selected_todo = 0;
        }
        _ => {}
    }
    Ok(())
}

fn handle_add_todo_title(app: &mut App, key: KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Esc => {
            app.mode = Mode::TodoNormal;
        }
        KeyCode::Enter => {
            let title = app.todo_add_title.trim().to_string();
            if title.is_empty() {
                app.status_message = Some("Title cannot be empty".to_string());
                return Ok(());
            }
            app.todo_add_title = title;
            app.todo_add_priority.clear();
            app.mode = Mode::AddTodoPriority;
        }
        KeyCode::Backspace => {
            app.todo_add_title.pop();
        }
        KeyCode::Char(c) => {
            app.todo_add_title.push(c);
        }
        _ => {}
    }
    Ok(())
}

fn handle_add_todo_priority(app: &mut App, key: KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Esc => {
            app.mode = Mode::TodoNormal;
        }
        KeyCode::Char('1') => {
            app.todo_add_priority = "high".to_string();
            app.tags_buffer.clear();
            app.tag_suggestions.clear();
            app.selected_suggestion = 0;
            app.mode = Mode::AddTodoTags;
        }
        KeyCode::Char('2') => {
            app.todo_add_priority = "med".to_string();
            app.tags_buffer.clear();
            app.tag_suggestions.clear();
            app.selected_suggestion = 0;
            app.mode = Mode::AddTodoTags;
        }
        KeyCode::Char('3') => {
            app.todo_add_priority = "low".to_string();
            app.tags_buffer.clear();
            app.tag_suggestions.clear();
            app.selected_suggestion = 0;
            app.mode = Mode::AddTodoTags;
        }
        _ => {}
    }
    Ok(())
}

fn handle_add_todo_tags(app: &mut App, key: KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Esc => {
            app.mode = Mode::TodoNormal;
            app.tag_suggestions.clear();
            app.selected_suggestion = 0;
        }
        KeyCode::Tab => {
            if !app.tag_suggestions.is_empty() {
                let mut buf = app.tags_buffer.clone();
                app.accept_tag_suggestion(&mut buf);
                app.tags_buffer = buf;
            }
        }
        KeyCode::Up => {
            app.move_suggestion_selection(-1);
        }
        KeyCode::Down => {
            app.move_suggestion_selection(1);
        }
        KeyCode::Enter => {
            let tags: Vec<String> = app
                .tags_buffer
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            let title = app.todo_add_title.clone();
            let priority = app.todo_add_priority.clone();
            db::insert_todo(&app.conn, &title, &priority, &tags, None)?;
            app.refresh_todos()?;
            app.status_message = Some(format!("Todo '{}' created", title));
            app.status_expires = Some(Instant::now() + Duration::from_secs(3));
            app.mode = Mode::TodoNormal;
            app.tag_suggestions.clear();
            app.selected_suggestion = 0;
        }
        KeyCode::Backspace => {
            app.tags_buffer.pop();
            app.update_tag_suggestions(&app.tags_buffer.clone());
        }
        KeyCode::Char(c) => {
            app.tags_buffer.push(c);
            app.update_tag_suggestions(&app.tags_buffer.clone());
        }
        _ => {}
    }
    Ok(())
}

fn open_selected_note(
    app: &mut App,
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
) -> Result<()> {
    let (title, id, old_contents) = match app.selected_note() {
        Some(n) => (n.title.clone(), n.id, n.note.clone()),
        None => {
            app.status_message = Some("No note selected".to_string());
            return Ok(());
        }
    };

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    let result = utils::get_user_input_with_contents(&title, &old_contents);

    enable_raw_mode()?;
    execute!(terminal.backend_mut(), EnterAlternateScreen)?;
    terminal.hide_cursor()?;
    terminal.clear()?;

    match result {
        Ok(new_contents) => {
            if new_contents != old_contents {
                db::update_note(&app.conn, id, &new_contents)?;
                db::mark_summary_stale(&app.conn, id)?;
                app.refresh_notes()?;
                app.status_message = Some(format!("Note '{}' updated", title));
                // Clear displayed summary since content changed
                if app.showing_summary {
                    app.showing_summary = false;
                    app.summary_content = None;
                    app.summary_stale = false;
                    app.summary_force_regen = false;
                }
            }
        }
        Err(e) => {
            app.status_message = Some(format!("Error: {}", e));
        }
    }
    Ok(())
}

fn summarize_selected_note(app: &mut App) -> Result<()> {
    let note = match app.selected_note() {
        Some(n) => n.clone(),
        None => {
            app.status_message = Some("No note selected".to_string());
            return Ok(());
        }
    };

    // If already showing a stale summary, second :s forces regen
    if app.showing_summary && app.summary_stale && !app.summary_force_regen {
        app.summary_force_regen = true;
    }

    // Check cache
    if !app.summary_force_regen {
        if let Some((cached, stale)) = db::get_summary(&app.conn, note.id)? {
            app.showing_summary = true;
            app.summary_stale = stale;
            app.summary_force_regen = false;
            if stale {
                app.summary_content = Some(cached);
                app.status_message = Some("Summary may be outdated. Press :s again to regenerate.".to_string());
            } else {
                app.summary_content = Some(cached);
                app.status_message = None;
            }
            return Ok(());
        }
    }

    // Generate new summary
    app.status_message = Some("Generating summary...".to_string());

    match llm::summarize_note(&note.title, &note.note) {
        Ok(summary) => {
            db::set_summary(&app.conn, note.id, &summary)?;
            app.showing_summary = true;
            app.summary_content = Some(summary);
            app.summary_stale = false;
            app.summary_force_regen = false;
            app.status_message = None;
        }
        Err(e) => {
            app.status_message = Some(format!("Summary error: {}", e));
        }
    }
    Ok(())
}
