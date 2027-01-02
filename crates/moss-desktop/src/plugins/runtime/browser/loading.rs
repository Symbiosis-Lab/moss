//! Loading state of the browser panel.
//!
//! Pure data, no Tauri types: each method says what the host must do next
//! (`true` means hide or show the single browser-panel webview now). The host
//! in `browser.rs` performs the hide/show and the emits.

/// One record for the browser panel's webview and the page it is loading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelLoad {
    /// No browser-panel webview.
    Absent,
    /// The panel waits for a page. `navigation` is `None` until a URL is requested.
    Loading { navigation: Option<u64> },
    /// The requested page has been revealed at its slot. `finished` is true when
    /// the page reported Finished, false when the deadline revealed it first.
    Shown { finished: bool },
    /// No page came by the deadline, or the reachability probe gave up on it
    /// first. The webview stays hidden under the shell's failure view.
    /// `navigation`: the one that failed, which the probe may still explain.
    Failed { navigation: Option<u64> },
    /// A page opened to be revealed after its fill, out of sight with its page
    /// running. `token` is the navigation while `Loading`, and names the park
    /// deadline that applies.
    Parked { token: u64, phase: Park },
    /// A live page kept in view under the closing drop until it closes or the
    /// next page replaces it. Finished, the deadline and failure reports leave it be.
    Held,
    /// A parked page shown after its fill was refused, input guard still on until
    /// the next fill ends or the deadline `token` passes. `filling`: that fill runs.
    Guarded { token: u64, filling: bool },
}

/// Where a parked page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Park {
    Loading,
    /// Loaded, waiting for a fill.
    Waiting,
    /// A fill runs; the deadline leaves it be.
    Filling,
}

impl PanelLoad {
    /// `open_action_panel` without a URL: the panel waits in its loading state.
    pub(crate) fn open_without_url(&mut self) {
        *self = PanelLoad::Loading { navigation: None };
    }

    /// A navigation was requested (open with a URL, or Retry). The webview is
    /// hidden until this navigation reports Finished or its deadline passes.
    pub(crate) fn begin_navigation(&mut self, id: u64) {
        *self = PanelLoad::Loading { navigation: Some(id) };
    }

    /// A navigation whose page stays parked until its fill ends.
    pub(crate) fn begin_parked_navigation(&mut self, id: u64) {
        *self = PanelLoad::Parked { token: id, phase: Park::Loading };
    }

    /// Reveal the page of navigation `id`: `finished` for a Finished report,
    /// `false` for the deadline. `true` means show it now. A parked page that
    /// loads waits for its fill; the load deadline leaves it be.
    pub(crate) fn reveal(&mut self, id: u64, finished: bool) -> bool {
        match *self {
            PanelLoad::Parked { token, phase: Park::Loading } if token == id => {
                if finished {
                    *self = PanelLoad::Parked { token, phase: Park::Waiting };
                }
                false
            }
            PanelLoad::Loading { navigation: Some(current) } if current == id => {
                *self = PanelLoad::Shown { finished };
                true
            }
            _ => false,
        }
    }

    /// No page arrived in time. `true` means hide the webview now and report
    /// it. A page that finished loading ignores a failure report.
    /// A page revealed by the deadline can still fail: it was shown before it
    /// finished. An absent panel has nothing to hide.
    pub(crate) fn fail(&mut self) -> bool {
        match *self {
            PanelLoad::Absent | PanelLoad::Held | PanelLoad::Shown { finished: true } | PanelLoad::Guarded { .. } => false,
            PanelLoad::Loading { .. } | PanelLoad::Shown { .. } | PanelLoad::Failed { .. } | PanelLoad::Parked { .. } => {
                *self = PanelLoad::Failed { navigation: self.navigation() };
                true
            }
        }
    }

    /// A page came after its load was given up on. `true` means show it now.
    pub(crate) fn arrive_late(&mut self) -> bool {
        let late = self.is_failed();
        if late { *self = PanelLoad::Shown { finished: false }; }
        late
    }

    /// Whether a navigation hides the webview until the new page is ready. A
    /// held page stays in view, so a hand-over shows it until the next page paints.
    pub(crate) fn hides_for_navigation(&self) -> bool {
        *self != PanelLoad::Held
    }

    /// Keep a live page as it is. `false` when there is no panel.
    pub(crate) fn hold(&mut self) -> bool {
        if *self == PanelLoad::Absent {
            return false;
        }
        *self = PanelLoad::Held;
        true
    }

    /// A fill began on a parked page.
    pub(crate) fn fill_started(&mut self) {
        match *self {
            PanelLoad::Parked { token, .. } => *self = PanelLoad::Parked { token, phase: Park::Filling },
            PanelLoad::Guarded { token, .. } => *self = PanelLoad::Guarded { token, filling: true },
            _ => {}
        }
    }

    /// A fill on a parked page was refused as a paste that changed nothing, and the
    /// plugin may try once more: show the page but keep the input guard on. `true`
    /// means show it now. Only a parked page is kept so, so a second refusal ends it.
    pub(crate) fn fill_refused(&mut self, token: u64) -> bool {
        if !self.is_parked() {
            return false;
        }
        *self = PanelLoad::Guarded { token, filling: false };
        true
    }

    /// A fill ended. `next` is the deadline token when another fill follows;
    /// `None` reveals. `true` means show it now.
    pub(crate) fn fill_ended(&mut self, next: Option<u64>) -> bool {
        if self.is_guarded() {
            *self = PanelLoad::Shown { finished: true };
            return true;
        }
        if !self.is_parked() {
            return false;
        }
        match next {
            Some(token) => {
                *self = PanelLoad::Parked { token, phase: Park::Waiting };
                false
            }
            None => {
                *self = PanelLoad::Shown { finished: true };
                true
            }
        }
    }

    /// A fill ended though its page never came, so it ran on nothing or on the
    /// page before: the page shows when it loads, as one opened without a fill.
    /// `false` when not parked.
    pub(crate) fn fill_missed(&mut self) -> bool {
        let PanelLoad::Parked { token, .. } = *self else { return false };
        *self = PanelLoad::Loading { navigation: Some(token) };
        true
    }

    /// The park deadline `token` passed: reveal a parked page no fill is running on.
    pub(crate) fn park_deadline(&mut self, token: u64) -> bool {
        match *self {
            PanelLoad::Parked { token: current, phase } if current == token && phase != Park::Filling => {
                *self = PanelLoad::Shown { finished: phase == Park::Waiting };
                true
            }
            PanelLoad::Guarded { token: current, filling: false } if current == token => {
                *self = PanelLoad::Shown { finished: true };
                true
            }
            _ => false,
        }
    }

    /// The parked page asks the person to sign in or prove they are human.
    pub(crate) fn sign_in_seen(&mut self) -> bool {
        if self.is_guarded() {
            *self = PanelLoad::Shown { finished: true };
            return true;
        }
        let PanelLoad::Parked { phase, .. } = *self else { return false };
        *self = PanelLoad::Shown { finished: phase != Park::Loading };
        true
    }

    pub(crate) fn is_failed(&self) -> bool {
        matches!(*self, PanelLoad::Failed { .. })
    }

    /// Whether the webview is parked out of sight for a fill.
    pub(crate) fn is_parked(&self) -> bool {
        matches!(*self, PanelLoad::Parked { .. })
    }

    /// The deadline token of a page kept guarded.
    pub(crate) fn guard_token(&self) -> Option<u64> {
        match *self {
            PanelLoad::Guarded { token, .. } => Some(token),
            _ => None,
        }
    }

    /// The longest a second fill may keep the guard: ends it even mid-fill.
    pub(crate) fn guard_limit(&mut self, token: u64) -> bool {
        if self.guard_token() != Some(token) {
            return false;
        }
        *self = PanelLoad::Shown { finished: true };
        true
    }

    /// Whether the page shows with its input guard still on, for a second fill.
    pub(crate) fn is_guarded(&self) -> bool {
        matches!(*self, PanelLoad::Guarded { .. })
    }

    /// Whether the page of the panel has been revealed.
    pub(crate) fn is_shown(&self) -> bool {
        matches!(*self, PanelLoad::Shown { .. } | PanelLoad::Guarded { .. })
    }

    /// The panel was destroyed.
    pub(crate) fn closed(&mut self) {
        *self = PanelLoad::Absent;
    }

    /// The navigation a Finished event or the probe's answer belongs to: the one
    /// awaited, or the one that failed.
    pub(crate) fn navigation(&self) -> Option<u64> {
        match *self {
            PanelLoad::Loading { navigation } | PanelLoad::Failed { navigation } => navigation,
            PanelLoad::Parked { token, phase: Park::Loading } => Some(token),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "loading_tests.rs"]
mod tests;
