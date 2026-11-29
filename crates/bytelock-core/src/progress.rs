// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

/// What a lock or unlock is doing right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Preparing,
    DerivingKey,
    Encrypting,
    Verifying,
    Decrypting,
    Finishing,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Stage::Preparing => "Preparing",
            Stage::DerivingKey => "Deriving key",
            Stage::Encrypting => "Encrypting",
            Stage::Verifying => "Verifying",
            Stage::Decrypting => "Decrypting",
            Stage::Finishing => "Finishing",
        }
    }

    fn from_u8(v: u8) -> Stage {
        match v {
            1 => Stage::DerivingKey,
            2 => Stage::Encrypting,
            3 => Stage::Verifying,
            4 => Stage::Decrypting,
            5 => Stage::Finishing,
            _ => Stage::Preparing,
        }
    }
}

/// Shared between a running job and whoever watches it (another thread).
#[derive(Default, Debug)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
    stage: AtomicU8,
    cancel: AtomicBool,
}

impl Progress {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stage(&self) -> Stage {
        Stage::from_u8(self.stage.load(Ordering::Relaxed))
    }

    /// Bytes done and total for the current stage.
    pub fn bytes(&self) -> (u64, u64) {
        (
            self.done.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
        )
    }

    pub fn fraction(&self) -> f32 {
        let (d, t) = self.bytes();
        if t == 0 {
            0.0
        } else {
            (d as f64 / t as f64).min(1.0) as f32
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub(crate) fn begin(&self, stage: Stage, total: u64) {
        self.stage.store(stage as u8, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
        self.done.store(0, Ordering::Relaxed);
    }

    pub(crate) fn add(&self, n: u64) {
        self.done.fetch_add(n, Ordering::Relaxed);
    }
}

pub(crate) fn begin(p: Option<&Progress>, stage: Stage, total: u64) {
    if let Some(p) = p {
        p.begin(stage, total);
    }
}

pub(crate) fn add(p: Option<&Progress>, n: u64) {
    if let Some(p) = p {
        p.add(n);
    }
}

pub(crate) fn check(p: Option<&Progress>) -> crate::Result<()> {
    if p.is_some_and(|p| p.is_cancelled()) {
        Err(crate::Error::Cancelled)
    } else {
        Ok(())
    }
}
