// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

//! `bytelock`: lock and unlock files and folders from the command line.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use bytelock_core::{self as core, Level, LockOptions, Progress, UnlockOptions};
use clap::{Parser, Subcommand};
use zeroize::Zeroizing;

#[derive(Parser)]
#[command(
    name = "bytelock",
    version = core::build_info::VERSION,
    long_version = core::build_info::LONG_VERSION,
    after_help = "ByteLock - made by RMS Studios. Free software under the GNU GPL v3 or later; `bytelock --version` shows the full notice.",
    about = "Encrypt files and folders with a key only you know."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Encrypt files and/or folders into one .blk file.
    Lock {
        /// Files and folders to lock.
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Strength: min, standard, high or max (see `bytelock levels`).
        #[arg(short, long, default_value = "standard", value_parser = parse_level)]
        level: Level,
        /// A reminder shown when unlocking. Stored as plain text: anyone can read it.
        #[arg(long, default_value = "")]
        hint: String,
        /// Output file, or a folder to put it in.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Replace the output file if it exists.
        #[arg(long)]
        overwrite: bool,
        /// Delete the originals after the locked file has been written and verified.
        #[arg(long)]
        delete_originals: bool,
        /// Don't ask for confirmation (weak key, deleting originals).
        #[arg(short, long)]
        yes: bool,
        /// Read the key from the first line of standard input instead of prompting.
        #[arg(long)]
        key_stdin: bool,
    },
    /// Decrypt a .blk file.
    Unlock {
        file: PathBuf,
        /// Folder to unlock into (default: the .blk file's folder).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Replace existing files and folders with the same names.
        #[arg(long)]
        overwrite: bool,
        /// Read the key from the first line of standard input instead of prompting.
        #[arg(long)]
        key_stdin: bool,
    },
    /// Show what a .blk file reveals without the key (hint, level, size).
    Info { file: PathBuf },
    /// Explain the strength levels.
    Levels,
}

fn parse_level(s: &str) -> Result<Level, String> {
    Level::parse(s).ok_or_else(|| format!("unknown level {s:?} (use min, standard, high or max)"))
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // Look for a newer build while the command runs.
    let update = {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(core::update::check(Duration::from_secs(3)));
        });
        rx
    };
    let code = match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bytelock: {e}");
            ExitCode::FAILURE
        }
    };
    // Don't hold the command up for long on a slow network.
    if let Ok(Some(r)) = update.recv_timeout(Duration::from_millis(1500)) {
        eprintln!(
            "
bytelock: update available: {} (you have {}). It's recommended to update: {}",
            r.title,
            core::build_info::short(),
            r.url
        );
    }
    code
}

fn read_key_stdin() -> Result<Zeroizing<String>, String> {
    let mut line = Zeroizing::new(String::new());
    io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| format!("reading key: {e}"))?;
    let trimmed = line.trim_end_matches(['\r', '\n']).len();
    line.truncate(trimmed);
    Ok(line)
}

fn prompt_key(prompt: &str) -> Result<Zeroizing<String>, String> {
    rpassword::prompt_password(prompt)
        .map(Zeroizing::new)
        .map_err(|e| format!("reading key: {e}"))
}

fn confirm(question: &str) -> bool {
    if !io::stdin().is_terminal() {
        return false;
    }
    eprint!("{question} [y/N] ");
    let _ = io::stderr().flush();
    let mut s = String::new();
    io::stdin().lock().read_line(&mut s).is_ok() && matches!(s.trim(), "y" | "Y" | "yes")
}

fn human(bytes: u64) -> String {
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u + 1 < units.len() {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", units[u])
    }
}

/// Runs `job` on a worker thread while drawing a progress line on stderr.
fn with_progress<T: Send + 'static>(job: impl FnOnce(&Progress) -> T + Send + 'static) -> T {
    let progress = Arc::new(Progress::new());
    let p = progress.clone();
    let handle = std::thread::spawn(move || job(&p));
    let show = io::stderr().is_terminal();
    while !handle.is_finished() {
        if show {
            let (done, total) = progress.bytes();
            let stage = progress.stage().label();
            if total > 0 {
                eprint!(
                    "\r\x1b[2K{stage}: {:>3.0}%  {} / {}",
                    progress.fraction() * 100.0,
                    human(done),
                    human(total)
                );
            } else {
                eprint!("\r\x1b[2K{stage}...");
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if show {
        eprint!("\r\x1b[2K");
    }
    handle.join().expect("worker thread panicked")
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.cmd {
        Cmd::Levels => {
            println!("Every level encrypts with XChaCha20-Poly1305 and a 256-bit key; none is \"weaker encryption\".");
            println!("Levels change how slow each key guess is and how much the file's size and name give away.\n");
            for l in Level::ALL {
                println!("{:<9} {}", l.name(), l.summary());
                println!("          {}\n", l.describe());
            }
            println!(
                "A long, unusual key matters more than the level: a 5-word passphrase at min beats"
            );
            println!("\"password1\" at max.");
            Ok(())
        }
        Cmd::Info { file } => {
            let info = core::info(&file).map_err(|e| e.to_string())?;
            let h = &info.header;
            println!("file:    {}", file.display());
            println!("size:    {}", human(info.file_size));
            println!(
                "level:   {} (Argon2id, {} MiB, {} passes)",
                h.level,
                h.kdf.mem_mib(),
                h.kdf.iterations
            );
            println!("padded:  {}", if h.padded { "yes" } else { "no" });
            let method =
                core::header::method(h.method).map(|m| format!("{} ({})", m.label(), m.name));
            let method = method.unwrap_or_else(|| format!("v{}", h.method));
            println!(
                "method:  {method}{}",
                if h.older_method() {
                    ", older but still supported"
                } else {
                    ""
                }
            );
            match &h.made_by {
                Some(b) => println!("made by: ByteLock build {}", b.describe()),
                None => println!(
                    "made by: an early ByteLock (header format 1, hint stored as plain text)"
                ),
            }
            if h.hint.is_empty() {
                println!("hint:    (none)");
            } else {
                println!("hint:    {}", h.hint);
            }
            Ok(())
        }
        Cmd::Lock {
            paths,
            level,
            hint,
            output,
            overwrite,
            delete_originals,
            yes,
            key_stdin,
        } => {
            let key = if key_stdin {
                read_key_stdin()?
            } else {
                let k = prompt_key("Key: ")?;
                let again = prompt_key("Key again: ")?;
                if *k != *again {
                    return Err("the two keys don't match".into());
                }
                k
            };
            core::check_key_and_hint(&key, &hint).map_err(|e| e.to_string())?;
            let s = core::key_strength(&key);
            if s.score < 3 {
                eprintln!(
                    "warning: this key looks {} to a guesser{}",
                    s.label,
                    s.warning.map(|w| format!(" ({w})")).unwrap_or_default()
                );
                if !yes && !key_stdin && !confirm("Use it anyway?") {
                    return Err("cancelled".into());
                }
            }
            if !hint.is_empty() {
                eprintln!(
                    "note: the hint isn't protected by your key. It's hidden from text editors, but any copy of ByteLock can show it to whoever has the file."
                );
            }
            if delete_originals
                && !yes
                && !confirm(
                    "Delete the originals after locking? Without the key they are gone for good.",
                )
            {
                return Err("cancelled (pass --yes to delete originals without asking)".into());
            }
            eprintln!(
                "ByteLock keeps no copy of your key. If you forget it, nobody can unlock this."
            );
            let opts = LockOptions {
                level,
                hint,
                output,
                overwrite,
                delete_originals,
            };
            let r = with_progress(move |p| core::lock(&paths, &key, &opts, Some(p)))
                .map_err(|e| e.to_string())?;
            println!(
                "locked {} file(s), {} folder(s), {} -> {}",
                r.files,
                r.folders,
                human(r.bytes),
                r.output.display()
            );
            for s in &r.skipped {
                eprintln!("skipped (link or special file): {}", s.display());
            }
            if !r.not_portable.is_empty() {
                eprintln!(
                    "warning: {} item(s) won't unlock on Windows (they unlock fine on Linux and macOS):",
                    r.not_portable.len()
                );
                for (path, why) in r.not_portable.iter().take(10) {
                    eprintln!("  {path}: {why}");
                }
                if r.not_portable.len() > 10 {
                    eprintln!("  ...and {} more", r.not_portable.len() - 10);
                }
            }
            if r.originals_deleted {
                if r.not_deleted.is_empty() {
                    println!("originals deleted");
                }
                for (p, e) in &r.not_deleted {
                    eprintln!("could not delete {}: {e}", p.display());
                }
            }
            Ok(())
        }
        Cmd::Unlock {
            file,
            output,
            overwrite,
            key_stdin,
        } => {
            let info = core::info(&file).map_err(|e| e.to_string())?;
            if !info.header.hint.is_empty() && !key_stdin {
                eprintln!("hint: {}", info.header.hint);
            }
            let key = if key_stdin {
                read_key_stdin()?
            } else {
                prompt_key("Key: ")?
            };
            let opts = UnlockOptions {
                output_dir: output,
                overwrite,
            };
            let r = with_progress(move |p| core::unlock(&file, &key, &opts, Some(p)))
                .map_err(|e| e.to_string())?;
            println!(
                "unlocked {} file(s), {} folder(s), {} into {}",
                r.files,
                r.folders,
                human(r.bytes),
                r.output_dir.display()
            );
            for c in &r.created {
                println!("  {}", c.display());
            }
            Ok(())
        }
    }
}
