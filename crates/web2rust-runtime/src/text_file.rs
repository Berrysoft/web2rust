//! A small byte-oriented model of a Pascal text file.
//!
//! Two flavours are used by the generated programs:
//!
//! * **input** files hold the raw bytes read from disk and a cursor.  Tangle
//!   and POOLtype treat files as byte streams, not Unicode text.
//! * **output** files are block-buffered in user space until `flush`/`close`/
//!   process exit.  A file is created/truncated by Pascal `rewrite`, or
//!   lazily on first write.  This avoids creating an empty `.pool` file when
//!   Tangle has no strings to write and avoids one OS write per character.
//!   Output files always use LF for `writeln` (Tangle opens Pascal and pool
//!   files in binary mode on Windows).
//!
//! Input semantics follow TeX Live's runtime for the programs ported here:
//!
//! * `\n`, `\r`, and `\r\n` terminate an input line;
//! * `eof` is true exactly when no byte remains;
//! * `eoln` is true when the next byte is CR, LF, or EOF;
//! * `read`/`f^`/`get` operate on raw bytes, including newline bytes;
//! * `readln` consumes through the next CR/LF/EOF, treating CRLF as one
//!   terminator;
//! * a blind `read` at EOF yields 255 (`get` simply stops at EOF).

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

static TTY_PREFIX: OnceLock<Mutex<Vec<u8>>> = OnceLock::new();
static OUTPUT_DIRECTORY: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
static JOBNAME: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static DEFAULT_FORMAT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static TFM_INDEX: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();
static SUPPRESS_TEX_HISTORY_PROMPT: AtomicBool = AtomicBool::new(false);
static ETEX_MODE: AtomicBool = AtomicBool::new(false);

const OUTPUT_BUFFER_CAPACITY: usize = 64 * 1024;

thread_local! {
    // Weak handles to output files, so fatal host exit paths can flush
    // buffered files before `process::exit` skips their destructors.
    static OPEN_OUTPUT_FILES: RefCell<Vec<Weak<RefCell<OutputFile>>>> =
        const { RefCell::new(Vec::new()) };
}

/// Install the synthetic first terminal line derived from TeX's command line.
pub fn set_tty_prefix(bytes: Vec<u8>) {
    let slot = TTY_PREFIX.get_or_init(|| Mutex::new(Vec::new()));
    SUPPRESS_TEX_HISTORY_PROMPT.store(!bytes.is_empty(), Ordering::Relaxed);
    *slot.lock().unwrap() = bytes;
}

/// Select the embedded `TEX.POOL` used by a generated TeX-like program.
pub fn set_etex_mode(enabled: bool) {
    ETEX_MODE.store(enabled, Ordering::Relaxed);
}

/// Install the `-output-directory` for dynamically opened TeX outputs.
pub fn set_output_directory(dir: Option<PathBuf>) {
    let slot = OUTPUT_DIRECTORY.get_or_init(|| Mutex::new(None));
    *slot.lock().unwrap() = dir;
}

/// Install the `-jobname` for TeX output files.
pub fn set_jobname(name: Option<String>) {
    let slot = JOBNAME.get_or_init(|| Mutex::new(None));
    *slot.lock().unwrap() = name;
}

/// Install the default format basename used when TeX asks for `plain.fmt`.
pub fn set_default_format(name: Option<String>) {
    let slot = DEFAULT_FORMAT.get_or_init(|| Mutex::new(None));
    *slot.lock().unwrap() = name;
}

#[derive(Debug, Clone)]
pub enum TextFile {
    Input {
        // Shared immutable bytes so cloning a `TextFile` for a Pascal
        // `var` file parameter is O(1) instead of copying the whole input.
        bytes: Rc<[u8]>,
        pos: usize,
    },
    /// TeX's `TTY:` input.  Command-line text is served first; further input
    /// is read from stdin one line at a time, only when TeX actually asks for
    /// it.  Reading stdin to EOF here would block every interactive run
    /// before TeX even starts on the command-line input file.
    Terminal(TerminalInput),
    /// An input named by the command line whose bytes are read on the first
    /// Pascal `reset(f)`.  WEAVE prints its banner and opens its TeX output
    /// before it resets the WEB/change files, so opening must be deferred
    /// until the generated program performs that reset.
    DeferredInput(DeferredInput),
    /// An unopened file variable (TeX opens its files dynamically).
    Closed,
    /// The TeX terminal output stream (`rewrite(termout,'TTY:',...)`).
    Stdout,
    Output(Rc<RefCell<OutputFile>>),
}

#[derive(Debug, Clone)]
pub struct DeferredInput {
    /// Candidate paths in kpathsea `web` lookup order (already extended
    /// with the default suffix).
    candidates: Vec<PathBuf>,
    /// The extended path shown in a missing-file diagnostic.
    display: PathBuf,
    /// Host executable basename used as the kpathsea fatal prefix.
    executable_name: String,
    /// Diagnostic style used when no candidate can be opened.
    missing_style: DeferredInputMissingStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeferredInputMissingStyle {
    /// Pascal/TANGLE/WEAVE `reset` on an input file parameter: kpathsea's
    /// `program: fatal: web file ... not found.` wording.
    WebNotFound,
    /// A command-line input whose open error is reported by the generated
    /// program's first `reset`: `path: reason` then `program: `.
    HostOpen,
}

/// Shared streaming input state behind TeX's `TTY:` file handle.
///
/// `TextFile::clone` is used for Pascal `var` file parameters and must keep
/// the same terminal stream; the inner `Rc` provides that sharing.  The
/// `RefCell` lets `eof`/`eoln`/`peek` fill the next line lazily even though
/// their public methods take `&self`.
#[derive(Debug, Clone)]
pub struct TerminalInput(Rc<RefCell<TerminalInputState>>);

#[derive(Debug)]
struct TerminalInputState {
    buffer: Vec<u8>,
    pos: usize,
    stdin_eof: bool,
}

impl TerminalInput {
    fn new(prefix: &[u8]) -> Self {
        // TeX's init_terminal calls input_ln(..., true), which skips one
        // leading byte.  The synthetic newline preserves that behavior;
        // command-line input follows on the first line.
        let mut buffer = Vec::with_capacity(prefix.len() + 1);
        buffer.push(b'\n');
        buffer.extend_from_slice(prefix);
        Self(Rc::new(RefCell::new(TerminalInputState {
            buffer,
            pos: 0,
            stdin_eof: false,
        })))
    }

    fn state(&self) -> std::cell::RefMut<'_, TerminalInputState> {
        self.0.borrow_mut()
    }
}

impl TerminalInputState {
    /// Read one more stdin line when the current buffer is exhausted.
    fn refill(&mut self) {
        if self.pos < self.buffer.len() || self.stdin_eof {
            return;
        }
        let mut line = Vec::new();
        match io::stdin().lock().read_until(b'\n', &mut line) {
            Ok(0) => {
                self.stdin_eof = true;
                self.buffer.clear();
                self.pos = 0;
            }
            Ok(_) => {
                // A Windows console delivers CRLF; C stdio reads the console
                // in text mode, so TeX sees a single LF line terminator.
                if line.ends_with(b"\r\n") {
                    let n = line.len();
                    line.truncate(n - 2);
                    line.push(b'\n');
                }
                self.buffer = line;
                self.pos = 0;
            }
            Err(_) => {
                self.stdin_eof = true;
                self.buffer.clear();
                self.pos = 0;
            }
        }
    }

    fn eof(&mut self) -> bool {
        self.refill();
        self.pos >= self.buffer.len()
    }

    fn eoln(&mut self) -> bool {
        self.refill();
        matches!(self.buffer.get(self.pos), None | Some(b'\r') | Some(b'\n'))
    }

    fn peek(&mut self) -> u8 {
        self.refill();
        self.buffer.get(self.pos).copied().unwrap_or(0xff)
    }

    fn get(&mut self) {
        self.refill();
        if self.pos < self.buffer.len() {
            self.pos += 1;
        }
    }

    fn read_char(&mut self) -> u8 {
        self.refill();
        match self.buffer.get(self.pos).copied() {
            Some(byte) => {
                self.pos += 1;
                byte
            }
            None => 0xff,
        }
    }

    fn read_ln(&mut self) {
        self.refill();
        while self.pos < self.buffer.len() && !matches!(self.buffer[self.pos], b'\r' | b'\n') {
            self.pos += 1;
        }
        if self.pos < self.buffer.len() {
            if self.buffer[self.pos] == b'\r' && self.buffer.get(self.pos + 1) == Some(&b'\n') {
                self.pos += 2;
            } else {
                self.pos += 1;
            }
        }
    }
}

#[derive(Debug)]
pub struct OutputFile {
    path: PathBuf,
    file: Option<File>,
    /// Basename of the host executable for kpathsea/perror-shaped fatal
    /// diagnostics; `None` keeps the generic runtime message.
    program: Option<String>,
    /// Current file-buffer word for typed output files.
    buffer: [u8; 8],
    /// User-space write buffer; flushed on capacity, explicit flush/close,
    /// normal drop, or through `flush_all_output_files()` on fatal exits.
    pending: Vec<u8>,
}

impl OutputFile {
    fn new(path: PathBuf, file: Option<File>, program: Option<String>) -> Self {
        Self {
            path,
            file,
            program,
            buffer: [0u8; 8],
            pending: Vec::with_capacity(OUTPUT_BUFFER_CAPACITY),
        }
    }

    fn write_buffered(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.pending.len() + bytes.len() > OUTPUT_BUFFER_CAPACITY {
            self.flush_buffered()?;
        }
        if bytes.len() >= OUTPUT_BUFFER_CAPACITY {
            if let Some(file) = self.file.as_mut() {
                file.write_all(bytes)?;
            }
        } else {
            self.pending.extend_from_slice(bytes);
        }
        Ok(())
    }

    fn flush_buffered(&mut self) -> io::Result<()> {
        if !self.pending.is_empty() {
            if let Some(file) = self.file.as_mut() {
                file.write_all(&self.pending)?;
            }
            self.pending.clear();
        }
        if let Some(file) = self.file.as_mut() {
            file.flush()?;
        }
        Ok(())
    }
}

impl Drop for OutputFile {
    fn drop(&mut self) {
        let _ = self.flush_buffered();
    }
}

fn register_output(handle: &Rc<RefCell<OutputFile>>) {
    OPEN_OUTPUT_FILES.with(|registry| {
        let mut registry = registry.borrow_mut();
        registry.retain(|weak| weak.strong_count() > 0);
        registry.push(Rc::downgrade(handle));
    });
}

/// Flush every live output file before a host exit path that skips drops.
pub fn flush_all_output_files() {
    OPEN_OUTPUT_FILES.with(|registry| {
        for weak in registry.borrow().iter() {
            if let Some(handle) = weak.upgrade()
                && let Ok(mut output) = handle.try_borrow_mut()
            {
                let _ = output.flush_buffered();
            }
        }
    });
}

impl TextFile {
    /// Construct an input file from bytes already read by the host.
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        TextFile::Input {
            bytes: Rc::from(bytes),
            pos: 0,
        }
    }

    /// Construct a file variable that is not open yet.
    pub fn closed() -> Self {
        TextFile::Closed
    }

    /// Construct an input that is read from disk when `reset` is called.
    /// `candidates` are tried in order; `display` is the extended path used
    /// in the missing-file diagnostic.
    pub fn deferred_input(
        candidates: Vec<PathBuf>,
        display: impl Into<PathBuf>,
        executable_name: impl Into<String>,
    ) -> Self {
        TextFile::DeferredInput(DeferredInput {
            candidates,
            display: display.into(),
            executable_name: executable_name.into(),
            missing_style: DeferredInputMissingStyle::WebNotFound,
        })
    }

    /// Construct a deferred command-line input.  The file is not read until
    /// the generated program first calls `reset`; an open failure is reported
    /// then in TeX Live's `<path>: reason` / `<program>: ` style.  This lets
    /// programs such as DVItype print their banner and option summary before
    /// diagnosing a missing input file.
    pub fn deferred_open(path: impl Into<PathBuf>, executable_name: impl Into<String>) -> Self {
        let path = path.into();
        TextFile::DeferredInput(DeferredInput {
            candidates: vec![path.clone()],
            display: path,
            executable_name: executable_name.into(),
            missing_style: DeferredInputMissingStyle::HostOpen,
        })
    }

    /// Construct a deferred output file.  Nothing is created on disk until
    /// Pascal `rewrite` or the first write.
    pub fn output(path: impl Into<PathBuf>) -> Self {
        let handle = Rc::new(RefCell::new(OutputFile::new(path.into(), None, None)));
        register_output(&handle);
        TextFile::Output(handle)
    }

    /// Like [`TextFile::output`], but open/write failures are reported in
    /// the host program's TeX Live style (`path: reason` then `program: `).
    pub fn output_for_program(path: impl Into<PathBuf>, program: impl Into<String>) -> Self {
        let handle = Rc::new(RefCell::new(OutputFile::new(
            path.into(),
            None,
            Some(program.into()),
        )));
        register_output(&handle);
        TextFile::Output(handle)
    }

    pub fn is_output(&self) -> bool {
        matches!(self, TextFile::Output(_))
    }

    // ------------------------------------------------------------------
    // Input operations
    // ------------------------------------------------------------------

    /// Pascal `reset(f)`: rewind an input file to its first byte.
    pub fn reset(&mut self) {
        match self {
            TextFile::Input { pos, .. } => *pos = 0,
            TextFile::Terminal(_) => {}
            TextFile::DeferredInput(deferred) => {
                let mut last_error = None;
                for candidate in &deferred.candidates {
                    match std::fs::read(candidate) {
                        Ok(bytes) => {
                            *self = TextFile::Input {
                                bytes: Rc::from(bytes),
                                pos: 0,
                            };
                            return;
                        }
                        Err(error) => last_error = Some(error),
                    }
                }
                if deferred.missing_style == DeferredInputMissingStyle::HostOpen {
                    let detail = match last_error.as_ref() {
                        None => "No such file or directory".to_owned(),
                        Some(error) => match error.kind() {
                            io::ErrorKind::NotFound => "No such file or directory".to_owned(),
                            io::ErrorKind::PermissionDenied => "Permission denied".to_owned(),
                            _ => error.to_string(),
                        },
                    };
                    let _ = io::stdout().flush();
                    flush_all_output_files();
                    let mut stderr = io::stderr().lock();
                    let _ = write!(
                        stderr,
                        "{}: {}\n{}: ",
                        deferred.display.display(),
                        detail,
                        deferred.executable_name
                    );
                    let _ = stderr.flush();
                    process::exit(1);
                }
                let _ = last_error;
                let label = deferred.display.to_string_lossy();
                // TeX Live's kpathsea fatal path goes through the C
                // `exit`, which flushes stdio's text-mode streams.  Our
                // stdout is line-buffered by Rust, so flush the banner
                // written before the first `reset`; stderr is text mode too.
                let _ = io::stdout().flush();
                flush_all_output_files();
                let mut stderr = io::stderr().lock();
                let newline: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
                let _ = stderr.write_all(deferred.executable_name.as_bytes());
                let _ = stderr.write_all(b": fatal: web file `");
                let _ = stderr.write_all(label.as_bytes());
                let _ = stderr.write_all(b"' not found.");
                let _ = stderr.write_all(newline);
                let _ = stderr.flush();
                process::exit(1);
            }
            TextFile::Output(_) => {}
            TextFile::Closed => {}
            TextFile::Stdout => {}
        }
    }

    /// Pascal `eof(f)`: true exactly when no byte remains.
    ///
    /// The ordinary input representation is a hot fast path: TANGLE, WEAVE
    /// and TeX test `eof`/`eoln`/`peek`/`get` per input character.  Keeping
    /// only that match small lets LLVM inline it into generated scanning
    /// loops and reuse the enum's input pointer/length; terminal/deferred
    /// files retain their original behavior through out-of-line helpers.
    #[inline(always)]
    pub fn eof(&self) -> bool {
        if let TextFile::Input { bytes, pos } = self {
            *pos >= bytes.len()
        } else {
            self.eof_slow()
        }
    }

    #[cold]
    #[inline(never)]
    fn eof_slow(&self) -> bool {
        match self {
            TextFile::Terminal(terminal) => terminal.state().eof(),
            TextFile::DeferredInput(_) | TextFile::Closed => true,
            TextFile::Output(_) | TextFile::Stdout => false,
            TextFile::Input { .. } => unreachable!(),
        }
    }

    /// Pascal `eoln(f)`: true when the next byte is CR, LF, or EOF.
    #[inline(always)]
    pub fn eoln(&self) -> bool {
        if let TextFile::Input { bytes, pos } = self {
            let index = *pos;
            if index >= bytes.len() {
                return true;
            }
            let byte = bytes[index];
            byte == b'\r' || byte == b'\n'
        } else {
            self.eoln_slow()
        }
    }

    #[cold]
    #[inline(never)]
    fn eoln_slow(&self) -> bool {
        match self {
            TextFile::Terminal(terminal) => terminal.state().eoln(),
            TextFile::DeferredInput(_) | TextFile::Closed => true,
            TextFile::Output(_) | TextFile::Stdout => false,
            TextFile::Input { .. } => unreachable!(),
        }
    }

    /// The current value of the Pascal file buffer, `f^`.
    #[inline(always)]
    pub fn peek(&self) -> u8 {
        if let TextFile::Input { bytes, pos } = self {
            let index = *pos;
            if index < bytes.len() {
                bytes[index]
            } else {
                0xff
            }
        } else {
            self.peek_slow()
        }
    }

    #[cold]
    #[inline(never)]
    fn peek_slow(&self) -> u8 {
        match self {
            TextFile::Terminal(terminal) => terminal.state().peek(),
            TextFile::DeferredInput(_)
            | TextFile::Output(_)
            | TextFile::Closed
            | TextFile::Stdout => 0xff,
            TextFile::Input { .. } => unreachable!(),
        }
    }

    /// Pascal `get(f)`: advance the file buffer by one byte.
    #[inline(always)]
    pub fn get(&mut self) {
        if let TextFile::Input { bytes, pos } = self {
            if *pos < bytes.len() {
                *pos += 1;
            }
        } else {
            self.get_slow();
        }
    }

    #[cold]
    #[inline(never)]
    fn get_slow(&mut self) {
        if let TextFile::Terminal(terminal) = self {
            terminal.state().get();
        }
    }

    /// Pascal `read(f, ch)` for a `char` target.
    ///
    /// Bytes are read blindly, including CR/LF.  At end-of-file the result is
    /// 255, which the POOLtype port relies on when the second checksum byte
    /// is missing.
    #[inline(always)]
    pub fn read_char(&mut self) -> u8 {
        if let TextFile::Input { bytes, pos } = self {
            let index = *pos;
            if index < bytes.len() {
                *pos = index + 1;
                bytes[index]
            } else {
                0xff
            }
        } else {
            self.read_char_slow()
        }
    }

    #[cold]
    #[inline(never)]
    fn read_char_slow(&mut self) -> u8 {
        match self {
            TextFile::Terminal(terminal) => terminal.state().read_char(),
            TextFile::DeferredInput(_)
            | TextFile::Output(_)
            | TextFile::Closed
            | TextFile::Stdout => 0xff,
            TextFile::Input { .. } => unreachable!(),
        }
    }

    /// Pascal `readln(f)`: starting at the current cursor, consume through
    /// the next CR, LF, or EOF; a CRLF pair is one terminator.
    #[inline]
    pub fn read_ln(&mut self) {
        if let TextFile::Input { bytes, pos } = self {
            let length = bytes.len();
            let mut index = *pos;
            while index < length {
                let byte = bytes[index];
                if byte == b'\r' || byte == b'\n' {
                    break;
                }
                index += 1;
            }
            if index < length {
                if bytes[index] == b'\r' && index + 1 < length && bytes[index + 1] == b'\n' {
                    index += 2;
                } else {
                    index += 1;
                }
            }
            *pos = index;
        } else {
            self.read_ln_slow();
        }
    }

    #[cold]
    #[inline(never)]
    fn read_ln_slow(&mut self) {
        if let TextFile::Terminal(terminal) = self {
            terminal.state().read_ln();
        }
    }

    // ------------------------------------------------------------------
    // Output operations
    // ------------------------------------------------------------------

    /// Pascal `rewrite(f)`: create/truncate an output file immediately.
    pub fn rewrite(&mut self) {
        if let TextFile::Output(handle) = self {
            let mut out = handle.borrow_mut();
            out.pending.clear();
            let path = out.path.clone();
            match OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&path)
            {
                Ok(file) => out.file = Some(file),
                Err(error) => report_output_error(&path, out.program.as_deref(), &error),
            }
        }
    }

    fn write_bytes_output(&mut self, bytes: &[u8]) {
        if matches!(self, TextFile::Stdout) {
            if bytes == b"**" && SUPPRESS_TEX_HISTORY_PROMPT.swap(false, Ordering::Relaxed) {
                return;
            }
            let mut stdout = io::stdout().lock();
            if let Err(error) = stdout.write_all(bytes) {
                eprintln!("web2rust runtime: write error: {error}");
                process::exit(1);
            }
            return;
        }
        let TextFile::Output(handle) = self else {
            panic!("web2rust runtime: write to an input file");
        };
        let mut out = handle.borrow_mut();
        if out.file.is_none() {
            let path = out.path.clone();
            match OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&path)
            {
                Ok(file) => out.file = Some(file),
                Err(error) => report_output_error(&path, out.program.as_deref(), &error),
            }
        }
        if let Err(error) = out.write_buffered(bytes) {
            eprintln!("web2rust runtime: write error: {error}");
            process::exit(1);
        }
    }

    /// Write raw bytes to an output file.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_bytes_output(bytes);
    }

    /// Pascal `set_pos(f, n)`: seek to byte `n`, or to end-of-file when `n` is
    /// negative.  Used by binary readers such as DVItype.
    pub fn set_pos(&mut self, position: i32) {
        if let TextFile::Input { bytes, pos } = self {
            *pos = if position < 0 {
                bytes.len()
            } else {
                (position as usize).min(bytes.len())
            };
        }
    }

    /// Pascal `cur_pos(f)`: current byte offset (length at EOF).
    pub fn cur_pos(&self) -> i32 {
        match self {
            TextFile::Input { pos, .. } => *pos as i32,
            _ => 0,
        }
    }

    /// Write a slice of integer byte values in bulk.
    ///
    /// Pascal byte files are often filled from arrays with `i32` elements
    /// (integer arithmetic); convert one chunk at a time and hand it to the
    /// normal buffered writer, keeping the fast path to one `RefCell` borrow
    /// per chunk instead of one per byte.
    #[inline]
    pub fn write_i32_bytes(&mut self, values: &[i32]) {
        if values.is_empty() {
            return;
        }
        if let TextFile::Output(handle) = self {
            let mut out = handle.borrow_mut();
            if out.file.is_some() && out.pending.len() + values.len() <= OUTPUT_BUFFER_CAPACITY {
                out.pending.extend(values.iter().map(|&value| value as u8));
                return;
            }
        }
        let mut bytes = Vec::with_capacity(values.len());
        bytes.extend(values.iter().map(|&value| value as u8));
        self.write_bytes_output(&bytes);
    }

    #[inline(always)]
    pub fn write_char(&mut self, value: u8) {
        // TeX/TANGLE/WEAVE print their output one character at a time.  Keep
        // the already-open output-file path tiny enough to inline into the
        // generated flush loops; lazy opening, capacity overflow, stdout and
        // error handling stay in the out-of-line generic byte writer.
        if let TextFile::Output(handle) = self {
            let mut out = handle.borrow_mut();
            if out.file.is_some() && out.pending.len() < OUTPUT_BUFFER_CAPACITY {
                out.pending.push(value);
                return;
            }
        }
        self.write_char_slow(value);
    }

    #[cold]
    #[inline(never)]
    fn write_char_slow(&mut self, value: u8) {
        self.write_bytes_output(&[value]);
    }

    /// Write a Pascal `integer`.  Width is accepted for source fidelity but
    /// not applied; TeX Live's POOLtype and Tangle both print integers
    /// without padding (`write(k:3)` produces `0`, not `  0`).
    pub fn write_int(&mut self, value: i32, _width: Option<i32>) {
        self.write_bytes_output(value.to_string().as_bytes());
    }

    /// Write a Pascal `boolean`.  Not exercised by Tangle's output, but kept
    /// for completeness of the Pascal builtins.
    pub fn write_boolean(&mut self, value: bool, _width: Option<i32>) {
        self.write_bytes_output(if value { b"TRUE" } else { b"FALSE" });
    }

    /// Write a Pascal `real` with optional field width and fractional digits.
    pub fn write_real(&mut self, value: f64, width: Option<i32>, precision: Option<i32>) {
        self.write_bytes_output(&format_pascal_real(value, width, precision));
    }

    /// `writeln` on a Pascal file emits a bare LF; Tangle's `.p` and `.pool`
    /// files are binary/text files written with `\n` line endings.
    #[inline(always)]
    pub fn write_newline(&mut self) {
        if let TextFile::Output(handle) = self {
            let mut out = handle.borrow_mut();
            if out.file.is_some() && out.pending.len() < OUTPUT_BUFFER_CAPACITY {
                out.pending.push(b'\n');
                return;
            }
        }
        self.write_newline_slow();
    }

    #[cold]
    #[inline(never)]
    fn write_newline_slow(&mut self) {
        if matches!(self, TextFile::Stdout) {
            self.write_bytes_output(if cfg!(windows) { b"\r\n" } else { b"\n" });
        } else {
            self.write_bytes_output(b"\n");
        }
    }

    /// Flush an output file (`break(f)` / normal exit).
    pub fn flush(&mut self) {
        match self {
            TextFile::Stdout => {
                let _ = io::stdout().flush();
            }
            TextFile::Output(handle) => {
                let _ = handle.borrow_mut().flush_buffered();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------
    // Dynamic typed files used by TeX
    // ------------------------------------------------------------------

    /// Open an input file by Pascal name (`reset(f, name, mode)`).
    /// Returns true on success; failures leave the variable closed so
    /// `erstat(f)` reports a nonzero status.
    pub fn open_input(&mut self, name: &[u8], width: usize) -> bool {
        let Some(cleaned) = clean_dynamic_name(name) else {
            *self = TextFile::Closed;
            return false;
        };
        if cleaned.eq_ignore_ascii_case("TTY:") {
            let prefix = TTY_PREFIX
                .get()
                .map(|slot| slot.lock().unwrap().clone())
                .unwrap_or_default();
            *self = TextFile::Terminal(TerminalInput::new(&prefix));
            let _ = width;
            return true;
        }
        if let Some(path) = resolve_dynamic_input(&cleaned)
            && let Ok(bytes) = std::fs::read(&path)
        {
            *self = TextFile::Input {
                bytes: Rc::from(bytes),
                pos: 0,
            };
            return true;
        }
        // Raw TeX normally loads TEX.POOL from disk.  The Rust port embeds
        // the TANGLE-generated pool (as generated Rust source in
        // `tex_pool.rs`, kept in version control) so host-only invocations
        // (no-argument startup, option diagnostics) work from an arbitrary
        // directory without the ignored `build/` tree.
        if cleaned.eq_ignore_ascii_case("TEX.POOL") {
            let pool: &'static [u8] = if ETEX_MODE.load(Ordering::Relaxed) {
                crate::etex_pool::ETEX_POOL
            } else {
                crate::tex_pool::TEX_POOL
            };
            *self = TextFile::Input {
                bytes: Rc::from(pool),
                pos: 0,
            };
            return true;
        }
        *self = TextFile::Closed;
        false
    }

    /// Open an output file by Pascal name (`rewrite(f, name, mode)`).
    pub fn open_output(&mut self, name: &[u8], _width: usize) -> bool {
        let Some(cleaned) = clean_dynamic_name(name) else {
            *self = TextFile::Closed;
            return false;
        };
        if cleaned.eq_ignore_ascii_case("TTY:") {
            *self = TextFile::Stdout;
            return true;
        }
        let path = output_redirection(&cleaned);
        match OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
        {
            Ok(file) => {
                let handle = Rc::new(RefCell::new(OutputFile::new(path, Some(file), None)));
                register_output(&handle);
                *self = TextFile::Output(handle);
                true
            }
            Err(_) => {
                *self = TextFile::Closed;
                false
            }
        }
    }

    /// Pascal `close(f)` / `aclose` on a typed file.
    pub fn close(&mut self) {
        self.flush();
        *self = TextFile::Closed;
    }

    /// Pascal `erstat(f)`: 0 for an open file, nonzero otherwise.
    pub fn erstat(&self) -> i32 {
        match self {
            TextFile::Input { .. }
            | TextFile::Terminal(_)
            | TextFile::Output(_)
            | TextFile::Stdout => 0,
            TextFile::DeferredInput(_) | TextFile::Closed => 1,
        }
    }

    /// Advance a typed file buffer by one element.
    pub fn get_element(&mut self, width: usize) {
        if let TextFile::Input { bytes, pos } = self {
            *pos = (*pos + width).min(bytes.len());
        }
    }

    /// Typed `eof(f)`.
    pub fn eof_element(&self, width: usize) -> bool {
        match self {
            TextFile::Input { bytes, pos } => *pos + width > bytes.len(),
            TextFile::Terminal(terminal) => terminal.state().eof(),
            TextFile::Output(_) => false,
            TextFile::Stdout => false,
            TextFile::DeferredInput(_) | TextFile::Closed => true,
        }
    }

    /// Read bytes for `f^` / field overlays of a typed file buffer.
    pub fn peek_buffer_bytes(&self, offset: usize, len: usize) -> [u8; 8] {
        let mut out = [0u8; 8];
        match self {
            TextFile::Input { bytes, pos } => {
                for (i, slot) in out.iter_mut().enumerate().take(len.min(8)) {
                    if let Some(byte) = bytes.get(pos + offset + i) {
                        *slot = *byte;
                    }
                }
            }
            TextFile::Output(handle) => {
                let outfile = handle.borrow();
                for (i, slot) in out.iter_mut().enumerate().take(len.min(8)) {
                    if offset + i < 8 {
                        *slot = outfile.buffer[offset + i];
                    }
                }
            }
            _ => {}
        }
        out
    }

    pub fn peek_buffer_u8(&self, offset: usize) -> u8 {
        self.peek_buffer_bytes(offset, 1)[0]
    }

    pub fn peek_buffer_u16(&self, offset: usize) -> u16 {
        u16::from_le_bytes(self.peek_buffer_bytes(offset, 2)[..2].try_into().unwrap())
    }

    pub fn peek_buffer_i16(&self, offset: usize) -> i16 {
        i16::from_le_bytes(self.peek_buffer_bytes(offset, 2)[..2].try_into().unwrap())
    }

    pub fn peek_buffer_u32(&self, offset: usize) -> u32 {
        u32::from_le_bytes(self.peek_buffer_bytes(offset, 4)[..4].try_into().unwrap())
    }

    pub fn peek_buffer_i32(&self, offset: usize) -> i32 {
        i32::from_le_bytes(self.peek_buffer_bytes(offset, 4)[..4].try_into().unwrap())
    }

    pub fn peek_buffer_f64(&self, offset: usize) -> f64 {
        f64::from_le_bytes(self.peek_buffer_bytes(offset, 8)[..8].try_into().unwrap())
    }

    pub fn set_buffer_bytes(&mut self, offset: usize, bytes: &[u8]) {
        if let TextFile::Output(handle) = self {
            let mut out = handle.borrow_mut();
            for (i, byte) in bytes.iter().enumerate() {
                if offset + i < 8 {
                    out.buffer[offset + i] = *byte;
                }
            }
        }
    }

    pub fn set_buffer_u8(&mut self, offset: usize, value: u8) {
        self.set_buffer_bytes(offset, &[value]);
    }

    pub fn set_buffer_u16(&mut self, offset: usize, value: u16) {
        self.set_buffer_bytes(offset, &value.to_le_bytes());
    }

    pub fn set_buffer_u32(&mut self, offset: usize, value: u32) {
        self.set_buffer_bytes(offset, &value.to_le_bytes());
    }

    pub fn set_buffer_i32(&mut self, offset: usize, value: i32) {
        self.set_buffer_bytes(offset, &value.to_le_bytes());
    }

    pub fn set_buffer_f64(&mut self, offset: usize, value: f64) {
        self.set_buffer_bytes(offset, &value.to_le_bytes());
    }

    /// Pascal `put(f)`: append the current element buffer to an output file.
    pub fn put_element(&mut self, width: usize) {
        let data = if let TextFile::Output(handle) = self {
            let mut out = handle.borrow_mut();
            let mut data = Vec::with_capacity(width.min(8));
            data.extend_from_slice(&out.buffer[..width.min(8)]);
            out.buffer = [0u8; 8];
            data
        } else {
            return;
        };
        self.write_bytes_output(&data);
    }
}

pub(crate) fn format_pascal_real(
    value: f64,
    width: Option<i32>,
    precision: Option<i32>,
) -> Vec<u8> {
    let text = match precision {
        Some(digits) if digits >= 0 => format!("{:.*}", digits as usize, value),
        _ => format!("{value}"),
    };
    if let Some(width) = width
        && width > 0
        && text.len() < width as usize
    {
        let mut padded = String::with_capacity(width as usize);
        for _ in 0..(width as usize - text.len()) {
            padded.push(' ');
        }
        padded.push_str(&text);
        padded.into_bytes()
    } else {
        text.into_bytes()
    }
}

fn clean_dynamic_name(name: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(name);
    let trimmed = text.trim_end_matches([' ', '\0']);
    if trimmed.is_empty() {
        return None;
    }
    let path = if let Some(index) = trimmed.find(':') {
        let prefix = &trimmed[..index];
        if prefix.len() > 1
            && !prefix.contains('\\')
            && !prefix.contains('/')
            && !prefix.eq_ignore_ascii_case("TTY")
        {
            &trimmed[index + 1..]
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    if path.is_empty() {
        None
    } else {
        Some(path.to_owned())
    }
}

fn output_redirection(cleaned: &str) -> PathBuf {
    let mut path = PathBuf::from(cleaned);
    if let Some(jobname) = JOBNAME.get().and_then(|slot| slot.lock().unwrap().clone()) {
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "log" | "dvi" | "fmt") {
            path.set_file_name(format!("{jobname}.{ext}"));
        }
    }
    if !path.is_absolute() {
        let directory = OUTPUT_DIRECTORY
            .get()
            .and_then(|slot| slot.lock().unwrap().clone());
        if let Some(directory) = directory {
            path = directory.join(path.file_name().unwrap_or(path.as_os_str()));
        }
    }
    path
}

fn resolve_dynamic_input(name: &str) -> Option<PathBuf> {
    let mut names = vec![name.to_owned()];
    if name.eq_ignore_ascii_case("plain.fmt")
        && let Some(fmt) = DEFAULT_FORMAT
            .get()
            .and_then(|slot| slot.lock().unwrap().clone())
    {
        names.insert(0, format!("{fmt}.fmt"));
    }
    let mut directories: Vec<PathBuf> = vec![PathBuf::new()];
    for variable in [
        "TEXINPUTS",
        "TEXFONTS",
        "TFMFONTS",
        "TEXFORMATS",
        "BIBINPUTS",
        "BSTINPUTS",
        "WEB2RUST_TEXMF",
        "TEXMFDIST",
    ] {
        if let Ok(value) = std::env::var(variable) {
            for entry in std::env::split_paths(&value) {
                if !entry.as_os_str().is_empty() {
                    directories.push(entry);
                }
            }
        }
    }
    for candidate in &names {
        for directory in &directories {
            let direct = directory.join(candidate);
            if direct.is_file() {
                return Some(direct);
            }
            if direct.extension().is_none() {
                let mut with_ext = direct.clone();
                with_ext.set_extension("tex");
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }
    if name.to_ascii_lowercase().ends_with(".tfm")
        && let Some(path) = lookup_tfm(&name.to_ascii_lowercase())
    {
        return Some(path);
    }
    None
}

fn collect_tfms(root: &Path, map: &mut HashMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_tfms(&path, map);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("tfm"))
            && let Some(name) = path.file_name().and_then(|name| name.to_str())
        {
            map.entry(name.to_ascii_lowercase()).or_insert(path);
        }
    }
}

fn tfm_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for variable in ["TFMFONTS", "TEXFONTS", "WEB2RUST_TEXMF_TFM"] {
        if let Ok(value) = std::env::var(variable) {
            for entry in std::env::split_paths(&value) {
                if !entry.as_os_str().is_empty() {
                    roots.push(entry);
                }
            }
        }
    }
    for root in [
        Path::new("C:/texlive/2026/texmf-dist/fonts/tfm"),
        Path::new("C:/texlive/2025/texmf-dist/fonts/tfm"),
        Path::new("/usr/share/texlive/texmf-dist/fonts/tfm"),
        Path::new("/usr/share/texmf-dist/fonts/tfm"),
        Path::new("/usr/share/texmf/fonts/tfm"),
    ] {
        if root.is_dir() {
            roots.push(root.to_path_buf());
        }
    }
    roots
}

fn lookup_tfm(name: &str) -> Option<PathBuf> {
    let roots = tfm_roots();
    // Fast path: most formats (including plain) use Computer Modern fonts in
    // `public/cm`.  Trying a handful of common TeX Live TFM directories
    // avoids recursively indexing the whole font tree just to find cmr10.
    for root in &roots {
        for subdir in [
            "public/cm",
            "public/knuth-lib",
            "public/amsfonts/cm",
            "public/amsfonts",
            "public/lm",
            "public/ec",
            "public/latex-fonts",
            "public",
            "",
        ] {
            let candidate = root.join(subdir).join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    // Fallback for less common font locations: build the recursive index
    // once, lazily, only when the common directories did not contain it.
    let slot = TFM_INDEX.get_or_init(|| {
        let mut map = HashMap::new();
        for root in tfm_roots() {
            collect_tfms(&root, &mut map);
        }
        Mutex::new(map)
    });
    slot.lock().unwrap().get(name).cloned()
}

fn report_output_error(path: &std::path::Path, program: Option<&str>, error: &io::Error) -> ! {
    flush_all_output_files();
    let detail = match error.kind() {
        io::ErrorKind::NotFound => "No such file or directory".to_owned(),
        io::ErrorKind::PermissionDenied => "Permission denied".to_owned(),
        _ => error.to_string(),
    };
    let mut stderr = io::stderr().lock();
    if let Some(program) = program {
        let newline: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
        let _ = stderr.write_all(path.as_os_str().as_encoded_bytes());
        let _ = stderr.write_all(b": ");
        let _ = stderr.write_all(detail.as_bytes());
        let _ = stderr.write_all(newline);
        let _ = stderr.write_all(program.as_bytes());
        let _ = stderr.write_all(b": ");
    } else {
        let _ = writeln!(
            stderr,
            "web2rust runtime: cannot open `{}` for writing: {error}",
            path.display()
        );
    }
    let _ = stderr.flush();
    process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> TextFile {
        TextFile::from_bytes(bytes.to_vec())
    }

    #[test]
    fn empty_file_is_at_eof_immediately() {
        let file = text(b"");
        assert!(file.eof());
        assert!(file.eoln());
    }

    #[test]
    fn three_line_ending_forms_are_recognised() {
        for separator in [b"\n".as_slice(), b"\r", b"\r\n"] {
            let mut data = b"02hi".to_vec();
            data.extend_from_slice(separator);
            data.extend_from_slice(b"*1");
            data.extend_from_slice(separator);
            let mut file = text(&data);
            assert!(!file.eof());
            assert_eq!(file.read_char(), b'0');
            assert_eq!(file.read_char(), b'2');
            assert_eq!(file.read_char(), b'h');
            assert_eq!(file.read_char(), b'i');
            assert!(file.eoln());
            assert!(!file.eof());
            file.read_ln();
            assert!(!file.eof());
            assert_eq!(file.read_char(), b'*');
            assert_eq!(file.read_char(), b'1');
            assert!(file.eoln());
            file.read_ln();
            assert!(file.eof());
        }
    }

    #[test]
    fn final_line_without_newline_is_at_eof_after_reading_last_char() {
        let mut file = text(b"02hi");
        assert_eq!(file.read_char(), b'0');
        assert_eq!(file.read_char(), b'2');
        assert_eq!(file.read_char(), b'h');
        assert!(!file.eof());
        assert_eq!(file.read_char(), b'i');
        assert!(file.eoln());
        assert!(file.eof());
        file.read_ln();
        assert!(file.eof());
    }

    #[test]
    fn readln_skips_unread_text_in_the_line() {
        let mut file = text(b"02hi   \nnext");
        assert_eq!(file.read_char(), b'0');
        assert_eq!(file.read_char(), b'2');
        file.read_ln();
        assert_eq!(file.read_char(), b'n');
    }

    #[test]
    fn read_char_consumes_newline_bytes_but_readln_does_not_absorb_a_second_line() {
        let mut file = text(b"0\n*");
        assert_eq!(file.read_char(), b'0');
        assert_eq!(file.read_char(), b'\n');
        assert!(!file.eoln());
        file.read_ln();
        assert!(file.eof());
        assert_eq!(file.read_char(), 0xff);
    }

    #[test]
    fn checksum_line_quirks_match_the_reference() {
        let mut file = text(b"*\nX\n");
        assert_eq!(file.read_char(), b'*');
        assert_eq!(file.read_char(), b'\n');
        file.read_ln();
        assert!(file.eof());

        let mut file = text(b"*\r\nX\n");
        assert_eq!(file.read_char(), b'*');
        assert_eq!(file.read_char(), b'\r');
        assert!(file.eoln());
        file.read_ln();
        assert!(!file.eof());
        assert_eq!(file.read_char(), b'X');
    }

    #[test]
    fn read_char_at_eof_yields_255_and_eoln_remains_true() {
        let mut file = text(b"0");
        assert_eq!(file.read_char(), b'0');
        assert!(file.eof());
        assert_eq!(file.read_char(), 0xff);
        assert!(file.eoln());
        assert!(file.eof());
    }

    #[test]
    fn reset_rewinds_and_restores_not_eof() {
        let mut file = text(b"*");
        file.read_char();
        file.read_ln();
        assert!(file.eof());
        file.reset();
        assert!(!file.eof());
        assert_eq!(file.read_char(), b'*');
    }

    #[test]
    fn get_and_peek_are_the_pascal_file_buffer() {
        let mut file = text(b"ab\r\ncd");
        assert_eq!(file.peek(), b'a');
        file.get();
        assert_eq!(file.peek(), b'b');
        file.get();
        assert!(file.eoln());
        file.read_ln();
        assert_eq!(file.peek(), b'c');
        file.get();
        file.get();
        assert!(file.eof());
        assert_eq!(file.peek(), 0xff);
    }

    #[test]
    fn output_file_is_lazy_until_written_or_rewritten() {
        let path =
            std::env::temp_dir().join(format!("web2rust-textfile-{}-lazy.tmp", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut file = TextFile::output(&path);
        assert!(!path.exists());
        file.write_bytes(b"hello");
        file.write_newline();
        file.write_int(42, Some(3));
        file.flush();
        assert_eq!(std::fs::read(&path).unwrap(), b"hello\n42");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rewrite_truncates_existing_output() {
        let path = std::env::temp_dir().join(format!(
            "web2rust-textfile-{}-rewrite.tmp",
            std::process::id()
        ));
        std::fs::write(&path, b"old content").unwrap();
        let mut file = TextFile::output(&path);
        file.rewrite();
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        file.write_char(b'x');
        file.flush();
        assert_eq!(std::fs::read(&path).unwrap(), b"x");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn deferred_input_reads_on_reset_and_rewinds() {
        let path = std::env::temp_dir().join(format!(
            "web2rust-textfile-{}-deferred.tmp",
            std::process::id()
        ));
        std::fs::write(&path, b"line one\nline two").unwrap();
        let mut file = TextFile::deferred_input(
            vec![path.with_extension("absent"), path.clone()],
            &path,
            "weave.exe",
        );
        // Before reset the file is an unopened placeholder.
        assert!(file.eof());
        assert!(file.eoln());
        file.reset();
        assert!(!file.eof());
        assert_eq!(file.peek(), b'l');
        assert_eq!(file.read_char(), b'l');
        file.read_ln();
        assert_eq!(file.read_char(), b'l');
        file.reset();
        assert_eq!(file.read_char(), b'l');
        let _ = std::fs::remove_file(&path);
    }
}
