use core::fmt;
#[cfg(feature = "std")]
use std::io::{self, Write};
#[cfg(feature = "std")]
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum DisplayLevel {
    #[default]
    None = 0,
    Error = 1,
    Progress = 2,
    Details = 3,
    Debug = 4,
}

impl From<u32> for DisplayLevel {
    fn from(level: u32) -> Self {
        match level {
            0 => Self::None,
            1 => Self::Error,
            2 => Self::Progress,
            3 => DisplayLevel::Details,
            _ => Self::Debug,
        }
    }
}

/// Display of progress and diagnostics during dictionary building.
///
/// Without the `std` feature there is no console to print to (and no clock
/// for periodic progress), so this is a zero-sized stub that discards
/// everything. The API is kept unchanged so call sites do not need to be
/// feature-gated.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Display {
    #[cfg(feature = "std")]
    level: DisplayLevel,
}

impl Display {
    pub(super) fn new(_level: DisplayLevel) -> Self {
        Self {
            #[cfg(feature = "std")]
            level: _level,
        }
    }

    pub(super) fn enabled(self, _level: DisplayLevel) -> bool {
        #[cfg(feature = "std")]
        {
            self.level >= _level
        }
        #[cfg(not(feature = "std"))]
        {
            false
        }
    }

    #[cfg(feature = "std")]
    fn log(self, level: DisplayLevel, args: fmt::Arguments<'_>, newline: bool) {
        if self.enabled(level) {
            let mut stderr = io::stderr().lock();
            if newline {
                let _ = writeln!(stderr, "{args}");
            } else {
                let _ = stderr.write_fmt(args);
            }
            let _ = stderr.flush();
        }
    }

    #[cfg(not(feature = "std"))]
    fn log(self, _level: DisplayLevel, _args: fmt::Arguments<'_>, _newline: bool) {}

    pub(super) fn error(self, args: fmt::Arguments<'_>) {
        self.log(DisplayLevel::Error, args, true);
    }

    pub(super) fn progress(self, args: fmt::Arguments<'_>) {
        self.log(DisplayLevel::Progress, args, true);
    }

    pub(super) fn details(self, args: fmt::Arguments<'_>) {
        self.log(DisplayLevel::Details, args, true);
    }

    pub(super) fn debug(self, args: fmt::Arguments<'_>) {
        self.log(DisplayLevel::Debug, args, true);
    }

    pub(super) fn lower(self) -> Self {
        #[cfg(feature = "std")]
        {
            Self::new(match self.level {
                DisplayLevel::None | DisplayLevel::Error => DisplayLevel::None,
                DisplayLevel::Progress => DisplayLevel::Error,
                DisplayLevel::Details => DisplayLevel::Progress,
                DisplayLevel::Debug => DisplayLevel::Details,
            })
        }
        #[cfg(not(feature = "std"))]
        {
            Self {}
        }
    }

    pub(super) fn notification_level(self) -> u32 {
        #[cfg(feature = "std")]
        {
            self.level as u32
        }
        #[cfg(not(feature = "std"))]
        {
            0
        }
    }

    /// Overwrites the progress line with spaces and returns the cursor to its start
    pub(super) fn clear_progress(self) {
        self.log(
            DisplayLevel::Progress,
            format_args!("\r{:79 }\r", ""),
            false,
        );
    }

    #[cfg(feature = "std")]
    pub(super) fn periodic_progress(
        self,
        progress_timer: &mut ProgressTimer,
        args: fmt::Arguments<'_>,
    ) {
        const REFRESH_RATE: Duration = Duration::from_millis(150);

        if self.enabled(DisplayLevel::Progress)
            && (progress_timer.last_update.elapsed() > REFRESH_RATE
                || self.enabled(DisplayLevel::Debug))
        {
            progress_timer.last_update = Instant::now();
            self.log(DisplayLevel::Progress, args, false);
        }
    }

    #[cfg(not(feature = "std"))]
    pub(super) fn periodic_progress(
        self,
        _progress_timer: &mut ProgressTimer,
        _args: fmt::Arguments<'_>,
    ) {
    }
}

/// Tracks when progress was last displayed, for [`Display::periodic_progress`].
///
/// Without the `std` feature there is no clock, so this is a zero-sized
/// placeholder.
#[cfg(feature = "std")]
#[derive(Debug)]
pub(super) struct ProgressTimer {
    last_update: Instant,
}

#[cfg(not(feature = "std"))]
#[derive(Debug, Default)]
pub(super) struct ProgressTimer;

impl ProgressTimer {
    pub(super) fn new() -> Self {
        #[cfg(feature = "std")]
        {
            Self {
                last_update: Instant::now(),
            }
        }
        #[cfg(not(feature = "std"))]
        {
            ProgressTimer
        }
    }
}
