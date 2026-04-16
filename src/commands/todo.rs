use anyhow::{bail, Result};
use crate::db;
use crate::utils;
use crate::TodoAction;

pub fn run(action: TodoAction) -> Result<()> {
    match action {
        TodoAction::Add { title, priority, tags, notify } => add(&title, &priority, &tags, notify.as_deref()),
        TodoAction::List { all, tag, priority } => list(all, tag.as_deref(), priority.as_deref()),
        TodoAction::Done { title } => done(&title),
        TodoAction::Edit { title, name, priority, tags, notify, no_notify } => {
            edit(&title, name.as_deref(), priority.as_deref(), tags.as_deref(), notify.as_deref(), no_notify)
        }
        TodoAction::Rm { title } => rm(&title),
    }
}

fn add(title: &str, priority: &str, tags: &[String], notify: Option<&str>) -> Result<()> {
    if !matches!(priority, "low" | "med" | "high") {
        bail!("Invalid priority '{}'. Must be low, med, or high.", priority);
    }
    if !tags.is_empty() {
        utils::validate_tags(tags)?;
    }

    let notify_at = match notify {
        Some(s) => Some(utils::parse_notify_time(s)?),
        None => None,
    };

    let conn = db::get_db()?;
    db::insert_todo(&conn, title, priority, tags, notify_at.as_deref())?;
    println!("Todo '{}' added (priority: {})", title, priority);
    Ok(())
}

fn list(all: bool, tag: Option<&str>, priority: Option<&str>) -> Result<()> {
    let conn = db::get_db()?;
    let todos = db::list_todos(&conn, all)?;

    if todos.is_empty() {
        println!("No todos found.");
        return Ok(());
    }

    println!(" {:<3} {:<30} {:<8} {:<20} {}", "#", "Title", "Priority", "Tags", "Notify");
    println!(" {:-<3} {:-<30} {:-<8} {:-<20} {:-<10}", "", "", "", "", "");

    for (i, todo) in todos.iter().enumerate() {
        // Apply filters
        if let Some(filter_priority) = priority {
            if todo.priority != filter_priority {
                continue;
            }
        }
        if let Some(filter_tag) = tag {
            if !todo.tags.iter().any(|t| t == filter_tag) {
                continue;
            }
        }

        let prefix = if todo.status == "done" { "x" } else { " " };
        let tags_display = serde_json::to_string(&todo.tags).unwrap_or_default();
        let notify_display = todo.notify_at.as_deref().unwrap_or("--");

        println!("{} {:<3} {:<30} {:<8} {:<20} {}",
            prefix, i + 1, todo.title, todo.priority, tags_display, notify_display);
    }
    Ok(())
}

fn done(title: &str) -> Result<()> {
    let conn = db::get_db()?;
    let todo = db::get_todo(&conn, title)?
        .ok_or_else(|| anyhow::anyhow!("Todo '{}' not found", title))?;

    if todo.status == "done" {
        println!("Todo '{}' is already done", title);
        return Ok(());
    }

    db::update_todo_status(&conn, todo.id, "done")?;
    println!("Todo '{}' marked as done", title);
    Ok(())
}

fn edit(title: &str, new_name: Option<&str>, priority: Option<&str>, tags: Option<&[String]>, notify: Option<&str>, no_notify: bool) -> Result<()> {
    let conn = db::get_db()?;
    let todo = db::get_todo(&conn, title)?
        .ok_or_else(|| anyhow::anyhow!("Todo '{}' not found", title))?;

    let mut changed = false;

    if let Some(new_title) = new_name {
        db::update_todo_title(&conn, todo.id, new_title)?;
        changed = true;
    }
    if let Some(p) = priority {
        if !matches!(p, "low" | "med" | "high") {
            bail!("Invalid priority '{}'. Must be low, med, or high.", p);
        }
        db::update_todo_priority(&conn, todo.id, p)?;
        changed = true;
    }
    if let Some(t) = tags {
        if !t.is_empty() {
            utils::validate_tags(t)?;
        }
        db::update_todo_tags(&conn, todo.id, t)?;
        changed = true;
    }
    if no_notify {
        db::update_todo_notify(&conn, todo.id, None)?;
        changed = true;
    } else if let Some(n) = notify {
        let ts = utils::parse_notify_time(n)?;
        db::update_todo_notify(&conn, todo.id, Some(&ts))?;
        changed = true;
    }

    if !changed {
        bail!("No fields to update. Use --name, --priority, --tags, --notify, or --no-notify");
    }

    println!("Todo '{}' updated", title);
    Ok(())
}

fn rm(title: &str) -> Result<()> {
    let conn = db::get_db()?;
    if db::delete_todo(&conn, title)? {
        println!("Todo '{}' removed", title);
    } else {
        println!("Todo '{}' not found", title);
    }
    Ok(())
}
