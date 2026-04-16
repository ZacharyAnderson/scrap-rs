mod commands;
mod db;
mod llm;
mod tui;
mod utils;
mod version_check;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "scrap", about = "A CLI note-taking app")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new note
    Add {
        /// Name of the note
        name: String,
        /// Tags for the note
        tags: Vec<String>,
    },
    /// Delete a note
    Delete {
        /// Name of the note to delete
        name: String,
    },
    /// Find and browse notes
    Find {
        /// Optional search query
        query: Option<String>,
    },
    /// Open and edit an existing note
    Open {
        /// Name of the note to open
        name: String,
    },
    /// Add or remove tags from a note
    EditTag {
        /// Add tags
        #[arg(long)]
        add: bool,
        /// Delete tags
        #[arg(long)]
        delete: bool,
        /// Name of the note
        name: String,
        /// Tags to add or remove
        tags: Vec<String>,
    },
    /// Write a note from stdin (create or update)
    Write {
        /// Name of the note
        name: String,
        /// Tags for the note
        tags: Vec<String>,
    },
    /// Read a note to stdout
    Read {
        /// Name of the note
        name: String,
    },
    /// List note names to stdout
    List {
        /// Filter by tag
        #[arg(long)]
        tag: Option<String>,
    },
    /// Append stdin content to an existing note
    Append {
        /// Name of the note
        name: String,
    },
    /// Export all notes to a SQL file
    Export {
        /// Output file path
        path: String,
    },
    /// Import notes from a SQL file
    Import {
        /// Input file path
        path: String,
        /// Overwrite all existing notes (default: append only)
        #[arg(long)]
        overwrite: bool,
    },
    /// Manage todos
    Todo {
        #[command(subcommand)]
        action: TodoAction,
    },
}

#[derive(Subcommand)]
pub enum TodoAction {
    /// Add a new todo
    Add {
        /// Title of the todo
        title: String,
        /// Priority: low, med, high
        #[arg(short, long, default_value = "med")]
        priority: String,
        /// Tags for the todo
        #[arg(short, long, num_args = 1..)]
        tags: Vec<String>,
        /// Notify time: 30m, 2h, 1d, 9:00am, 14:30
        #[arg(short, long)]
        notify: Option<String>,
    },
    /// List todos
    List {
        /// Show all todos including completed
        #[arg(short, long)]
        all: bool,
        /// Filter by tag
        #[arg(short, long)]
        tag: Option<String>,
        /// Filter by priority
        #[arg(short, long)]
        priority: Option<String>,
    },
    /// Mark a todo as done
    Done {
        /// Title of the todo
        title: String,
    },
    /// Edit a todo
    Edit {
        /// Title of the todo to edit
        title: String,
        /// New title
        #[arg(long)]
        name: Option<String>,
        /// New priority: low, med, high
        #[arg(short, long)]
        priority: Option<String>,
        /// Replace tags
        #[arg(short, long, num_args = 1..)]
        tags: Option<Vec<String>>,
        /// Set notify time
        #[arg(short, long)]
        notify: Option<String>,
        /// Clear notification
        #[arg(long)]
        no_notify: bool,
    },
    /// Remove a todo
    Rm {
        /// Title of the todo
        title: String,
    },
}

fn main() -> anyhow::Result<()> {
    // Check for updates (non-blocking, cached)
    version_check::check_for_updates();

    let cli = Cli::parse();

    match cli.command {
        None => tui::run(),
        Some(Commands::Add { name, tags }) => commands::add::run(&name, &tags),
        Some(Commands::Delete { name }) => commands::delete::run(&name),
        Some(Commands::Find { query: _ }) => tui::run(),
        Some(Commands::Open { name }) => commands::open::run(&name),
        Some(Commands::EditTag {
            add,
            delete,
            name,
            tags,
        }) => commands::edit_tag::run(&name, &tags, add, delete),
        Some(Commands::Write { name, tags }) => commands::write::run(&name, &tags),
        Some(Commands::Read { name }) => commands::read::run(&name),
        Some(Commands::List { tag }) => commands::list::run(tag.as_deref()),
        Some(Commands::Append { name }) => commands::append::run(&name),
        Some(Commands::Export { path }) => commands::export::run(&path),
        Some(Commands::Import { path, overwrite }) => commands::import::run(&path, overwrite),
        Some(Commands::Todo { action }) => commands::todo::run(action),
    }
}
