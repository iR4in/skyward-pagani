//! The browser page: how far its runtime has come, the address typed into
//! it, the page the runtime draws and the fingers on it, and what it
//! downloaded.

use super::*;
use std::sync::Arc;

/// The size the runtime lays a page out at, and the size it draws that
/// page on: the picture is this big whatever the screen is, and the page
/// scales it into so much of the screen as is left to it.
pub const VIEW_WIDTH: i32 = 360;
pub const VIEW_HEIGHT: i32 = 700;
pub const FRAME_WIDTH: u32 = 1080;
pub const FRAME_HEIGHT: u32 = 2100;

/// How far the browser's runtime has come.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum BrowserPhase {
    /// Nothing has been asked of it yet.
    #[default]
    Idle,
    /// Its runtime is looked for where it was left, and fetched where it is
    /// not.
    Checking,
    Downloading { done: u64, total: u64 },
    Unpacking { done: u64, total: u64 },
    /// Its runtime is in place and the browser itself is coming up.
    Starting,
    /// The browser itself draws the page.
    Ready,
    /// It did not come up, and this is why, as far as it was told.
    Failed(String),
}

/// What the browser is asked to do with the page it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserCmd {
    Open(String),
    Back,
    Forward,
    Reload,
    Stop,
    TouchDown(i32, i32),
    TouchMove(i32, i32),
    TouchUp(i32, i32),
    Key(u32),
    CancelDownload(u32),
}

/// How a download the browser made ended, or that it has not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserDownloadStatus {
    Downloading,
    Finished,
    Failed(String),
    Cancelled,
}

/// One file the browser is fetching, or fetched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserDownload {
    pub id: u32,
    pub name: String,
    pub percent: u8,
    pub received_kib: u64,
    pub total_kib: u64,
    pub status: BrowserDownloadStatus,
}

/// The browser, as the pages show it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BrowserState {
    pub phase: BrowserPhase,
    /// Where the browser is, as it last said.
    pub url: String,
    /// The address typed on the page, which is where the browser goes when
    /// the address bar is let go.
    pub url_draft: Line,
    /// The address bar is open and the keyboard types into it.
    pub editing_url: bool,
    /// The browser's own keyboard is up: the keys go to the page it draws,
    /// as they go to a field of a form on it.
    pub web_keyboard: bool,
    /// How far the page has come, from 0 to 100; 0 once it has.
    pub progress: u8,
    pub can_back: bool,
    pub can_forward: bool,
    /// Why the page did not load, where one did not.
    pub error: Option<String>,
    /// The page the runtime drew, as big as it draws one.
    pub frame: Option<Arc<Vec<u8>>>,
    /// What the browser downloaded, the last begun first.
    pub downloads: Vec<BrowserDownload>,
}

impl BrowserState {
    /// Forget the book of a browser that has ended: what it showed, and
    /// what it is fetching, which goes on no longer.
    pub fn reset_session(&mut self) {
        self.phase = BrowserPhase::Idle;
        self.url.clear();
        self.url_draft.clear();
        self.editing_url = false;
        self.web_keyboard = false;
        self.progress = 0;
        self.can_back = false;
        self.can_forward = false;
        self.error = None;
        self.frame = None;
        for d in &mut self.downloads {
            if matches!(d.status, BrowserDownloadStatus::Downloading) {
                d.status = BrowserDownloadStatus::Cancelled;
            }
        }
    }

    /// How many files the browser is fetching.
    pub fn active_downloads(&self) -> usize {
        self.downloads.iter().filter(|d| matches!(d.status, BrowserDownloadStatus::Downloading)).count()
    }

    /// Whether there are downloads finished, stopped or failed, which the
    /// list can clear away.
    pub fn has_clearable_downloads(&self) -> bool {
        self.downloads.iter().any(|d| !matches!(d.status, BrowserDownloadStatus::Downloading))
    }

    /// Whether the keyboard is up, over the address bar or the page.
    pub fn keyboard_open(&self) -> bool {
        self.editing_url || self.web_keyboard
    }
}

/// Where on the glass a finger at (`x`, `y`) lies on the page the runtime
/// draws, which fills `rect` and runs `full_h` down from its top: the
/// runtime is told a point of its own layout, 360 across and 700 down.
pub(super) fn map_viewport_point(rect: Rect, full_h: f32, x: f32, y: f32) -> (i32, i32) {
    let nx = ((x - rect.x) / rect.w.max(1.0)).clamp(0.0, 0.999);
    let ny = ((y - rect.y) / full_h.max(1.0)).clamp(0.0, 0.999);
    ((nx * VIEW_WIDTH as f32) as i32, (ny * VIEW_HEIGHT as f32) as i32)
}

impl App {
    /// How far the browser's runtime has come, as the runtime tells it.
    pub fn browser_phase(&mut self, phase: BrowserPhase) {
        self.state.browser.phase = phase;
        if self.screen() == Screen::Browser {
            self.refresh();
        }
    }

    /// Where the browser is and how far the page has come, as it tells of
    /// it, and why the page did not load where one did not.
    pub fn browser_status(&mut self, progress: u8, can_back: bool, can_forward: bool, uri: String, error: Option<String>) {
        let b = &mut self.state.browser;
        b.phase = BrowserPhase::Ready;
        // A page that did not load says nothing of the page that was there,
        // which stays as it was behind it.
        if error.is_none() {
            b.progress = progress;
            b.can_back = can_back;
            b.can_forward = can_forward;
        }
        if !uri.is_empty() {
            b.url = uri;
            if !b.editing_url {
                b.url_draft = Line::from(b.url.clone());
            }
        }
        b.error = error;
        if self.screen() == Screen::Browser {
            self.refresh_controls();
        }
    }

    /// A page the runtime drew, to show; the one it replaces is given back
    /// to be drawn on again.
    pub fn browser_frame(&mut self, rgba: Arc<Vec<u8>>) -> Option<Arc<Vec<u8>>> {
        let b = &mut self.state.browser;
        let was_ready = matches!(b.phase, BrowserPhase::Ready) && b.frame.is_some();
        let kb_open = b.keyboard_open();
        b.phase = BrowserPhase::Ready;
        let old = b.frame.replace(rgba);
        if self.screen() == Screen::Browser {
            // A page already on the screen takes only the band it is drawn
            // in; the first one, and one under a keyboard, is drawn whole,
            // as the keyboard decides how much of the page shows.
            if was_ready && !kb_open && self.frame.is_some() {
                let t = self.theme();
                let view_y = crate::pages::browser_view_y(&t) as u32;
                let full_h = (t.m.w as f32 * FRAME_HEIGHT as f32 / FRAME_WIDTH as f32).round() as u32;
                let end = (view_y + full_h).min(self.h);
                if end > view_y {
                    self.refresh_rows(view_y, end);
                } else {
                    self.refresh();
                }
            } else {
                self.refresh();
            }
        }
        old
    }

    /// The browser's own keyboard came up over the page, or went.
    pub fn browser_keyboard(&mut self, show: bool) {
        self.state.browser.web_keyboard = show;
        if show {
            self.state.browser.editing_url = false;
            self.state.layer = Layer::Letters;
        }
        if self.screen() == Screen::Browser {
            self.refresh();
        }
    }

    /// The browser did not come up, and this is why.
    pub fn browser_failed(&mut self, why: String) {
        self.state.browser.phase = BrowserPhase::Failed(why);
        if self.screen() == Screen::Browser {
            self.refresh();
        }
    }

    /// The browser's own controls drawn again: the band they lie in, above
    /// the page it draws, and the page itself where the runtime draws none.
    fn refresh_controls(&mut self) {
        if self.screen() == Screen::Browser && self.frame.is_some() {
            let t = self.theme();
            let end = (crate::pages::browser_view_y(&t) as u32).min(self.h);
            self.refresh_rows(0, end);
        } else {
            self.refresh();
        }
    }

    /// What the pages show of the downloads drew again, where one shows the
    /// browser: the mark of the toolbar while a download runs, and the list
    /// on the page of them.
    fn refresh_downloads(&mut self) {
        if matches!(self.screen(), Screen::Browser | Screen::BrowserDownloads) {
            self.refresh_controls();
        }
    }

    /// The download `id`, as the list has it, made to stand for one the
    /// list does not have yet.
    fn upsert_download(&mut self, id: u32, name: &str) -> &mut BrowserDownload {
        let list = &mut self.state.browser.downloads;
        if let Some(k) = list.iter().position(|d| d.id == id) {
            return &mut list[k];
        }
        list.insert(
            0,
            BrowserDownload { id, name: name.to_string(), percent: 0, received_kib: 0, total_kib: 0, status: BrowserDownloadStatus::Downloading },
        );
        &mut list[0]
    }

    pub fn browser_download_started(&mut self, id: u32, name: &str, now: u64) {
        let entry = self.upsert_download(id, name);
        *entry = BrowserDownload {
            id,
            name: name.to_string(),
            percent: 0,
            received_kib: 0,
            total_kib: 0,
            status: BrowserDownloadStatus::Downloading,
        };
        self.refresh_downloads();
        self.say(&texts::browser::download_started(self.state.lang, name), now);
    }

    pub fn browser_download_progress(&mut self, id: u32, name: &str, percent: u8, received_kib: u64, total_kib: u64) {
        let entry = self.upsert_download(id, name);
        entry.percent = percent.min(100);
        entry.received_kib = received_kib;
        entry.total_kib = total_kib;
        if !name.is_empty() {
            entry.name = name.to_string();
        }
        if self.screen() == Screen::BrowserDownloads {
            self.refresh();
        }
    }

    pub fn browser_download_finished(&mut self, id: u32, name: &str, now: u64) {
        let display = {
            let entry = self.upsert_download(id, name);
            if !name.is_empty() {
                entry.name = name.to_string();
            }
            entry.percent = 100;
            if entry.total_kib == 0 {
                entry.total_kib = entry.received_kib;
            }
            entry.status = BrowserDownloadStatus::Finished;
            entry.name.clone()
        };
        self.refresh_downloads();
        self.say(&texts::browser::download_finished(self.state.lang, &display), now);
    }

    pub fn browser_download_failed(&mut self, id: u32, error: &str, now: u64) {
        self.upsert_download(id, "").status = BrowserDownloadStatus::Failed(error.to_string());
        self.refresh_downloads();
        self.say(&texts::browser::download_failed(self.state.lang, error), now);
    }

    pub fn browser_download_cancelled(&mut self, id: u32, name: &str, now: u64) {
        let display = {
            let entry = self.upsert_download(id, name);
            if !name.is_empty() {
                entry.name = name.to_string();
            }
            entry.status = BrowserDownloadStatus::Cancelled;
            entry.name.clone()
        };
        self.refresh_downloads();
        self.say(&texts::browser::download_cancelled(self.state.lang, &display), now);
    }

    /// A key of the keyboard on the browser page: it types into the address
    /// bar while that is open, and goes to the page the runtime draws while
    /// the browser's own keyboard is up.
    pub(super) fn browser_typed(&mut self, cap: Cap) -> Vec<Effect> {
        if matches!(cap, Cap::Shift) {
            self.state.layer = if self.state.layer == Layer::Shifted { Layer::Letters } else { Layer::Shifted };
            return Vec::new();
        }
        if let Cap::Show(layer) = cap {
            self.state.layer = layer;
            return Vec::new();
        }
        // A capital lasts one letter, as it does on every other field.
        let shifted = self.state.layer == Layer::Shifted;
        if shifted && matches!(cap, Cap::Char(_) | Cap::Space) {
            self.state.layer = Layer::Letters;
        }
        if self.state.browser.editing_url {
            match cap {
                Cap::Char(ch) => self.state.browser.url_draft.insert(if shifted { ch.to_ascii_uppercase() } else { ch }),
                Cap::Space => self.state.browser.url_draft.insert(' '),
                Cap::Backspace => {
                    self.state.browser.url_draft.backspace();
                }
                // An empty address goes nowhere: the bar stays open, for
                // what is typed into it.
                Cap::Enter if !self.state.browser.url_draft.trim().is_empty() => {
                    let address = self.state.browser.url_draft.take();
                    self.state.browser.editing_url = false;
                    self.refresh_controls();
                    return vec![Effect::Browser(BrowserCmd::Open(address.trim().to_string()))];
                }
                _ => {}
            }
            self.refresh_controls();
            return Vec::new();
        }
        if !self.state.browser.web_keyboard {
            return Vec::new();
        }
        let code = match cap {
            Cap::Char(ch) => Some(ch as u32),
            Cap::Space => Some(' ' as u32),
            Cap::Backspace => Some(8),
            Cap::Enter => Some(13),
            _ => None,
        };
        code.map(|k| vec![Effect::Browser(BrowserCmd::Key(k))]).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::*;

    #[test]
    fn browser_opens_from_home_below_wlan_and_forwards_url_and_keys() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::Home, W, H, PPD);
        app.state.wlan = Some(Wlan::default());

        let fr = app.whole_frame(&f, &i);
        let at_wlan = fr.hits.iter().position(|h| h.action == Action::Open(Screen::Wlan)).unwrap();
        let at_browser = fr.hits.iter().position(|h| h.action == Action::Open(Screen::Browser)).unwrap();
        assert_eq!(at_browser, at_wlan + 1, "the browser sits directly below the WLAN on the home page");

        assert_eq!(tap(&mut app, &f, &i, Action::Open(Screen::Browser)), vec![Effect::StartBrowser]);
        assert_eq!(app.screen(), Screen::Browser);

        assert!(tap(&mut app, &f, &i, Action::BrowserEditUrl).is_empty());
        assert!(app.state.browser.editing_url);
        for ch in "example.com".chars() {
            assert!(tap(&mut app, &f, &i, Action::Type(Cap::Char(ch))).is_empty());
        }
        assert_eq!(
            tap(&mut app, &f, &i, Action::Type(Cap::Enter)),
            vec![Effect::Browser(BrowserCmd::Open("example.com".into()))]
        );
        assert!(!app.state.browser.editing_url);

        assert!(tap(&mut app, &f, &i, Action::BrowserKeyboard).is_empty());
        assert_eq!(tap(&mut app, &f, &i, Action::Type(Cap::Char('a'))), vec![Effect::Browser(BrowserCmd::Key('a' as u32))]);

        assert_eq!(tap(&mut app, &f, &i, Action::Back), vec![Effect::StopBrowser]);
        assert_eq!(app.screen(), Screen::Home);
    }

    #[test]
    fn viewport_touch_maps_linearly_to_wpe_logical_coords() {
        let rect = Rect::new(0.0, 200.0, 1080.0, 1800.0);
        let full_h = 2100.0;
        assert_eq!(map_viewport_point(rect, full_h, 0.0, 200.0), (0, 0));
        assert_eq!(map_viewport_point(rect, full_h, 540.0, 1250.0), (180, 350));
    }

    #[test]
    fn a_page_after_the_first_is_drawn_in_its_own_band_and_the_last_is_given_back() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::Browser, W, H, PPD);
        let frame1 = Arc::new(vec![0x11u8; (FRAME_WIDTH * FRAME_HEIGHT * 4) as usize]);
        assert!(app.browser_frame(frame1.clone()).is_none());
        let mut screen = Canvas::new(W, H);
        app.compose(&mut screen, &f, &i, "12:00", 0);

        let frame2 = Arc::new(vec![0x42u8; (FRAME_WIDTH * FRAME_HEIGHT * 4) as usize]);
        let prev = app.browser_frame(frame2).expect("gives back the page it replaces");
        assert!(Arc::ptr_eq(&prev, &frame1));
        assert!(app.frame.is_some(), "the controls above the page stay as they were drawn");
        assert!(!app.stale.is_empty(), "only the band of the page is drawn again");

        app.compose(&mut screen, &f, &i, "12:00", 16);
        let t = app.theme();
        let view_y = crate::pages::browser_view_y(&t) as u32;
        assert_eq!(screen.data[((view_y + 10) * W * 4) as usize], 0x42);
    }

    #[test]
    fn downloads_are_kept_while_the_browser_runs_behind_its_list() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::Home, W, H, PPD);
        app.state.wlan = Some(Wlan::default());
        assert_eq!(tap(&mut app, &f, &i, Action::Open(Screen::Browser)), vec![Effect::StartBrowser]);

        app.browser_download_started(7, "rom.zip", 10);
        app.browser_download_progress(7, "rom.zip", 42, 420, 1000);
        assert_eq!(app.state.browser.active_downloads(), 1);
        assert_eq!(app.state.browser.downloads[0].percent, 42);

        // The list of downloads opens over the browser, which runs on behind
        // it.
        assert!(tap(&mut app, &f, &i, Action::Open(Screen::BrowserDownloads)).is_empty());
        assert_eq!(app.screen(), Screen::BrowserDownloads);

        let fr = app.whole_frame(&f, &i);
        assert!(fr.hits.iter().any(|h| h.action == Action::BrowserCancelDownload(7)));
        assert_eq!(
            tap(&mut app, &f, &i, Action::BrowserCancelDownload(7)),
            vec![Effect::Browser(BrowserCmd::CancelDownload(7))]
        );
        app.browser_download_cancelled(7, "rom.zip", 20);
        assert_eq!(app.state.browser.active_downloads(), 0);

        app.browser_download_started(8, "boot.img", 30);
        app.browser_download_finished(8, "boot.img", 40);
        app.browser_download_started(9, "active.bin", 50);
        assert!(app.state.browser.has_clearable_downloads());
        assert!(tap(&mut app, &f, &i, Action::BrowserClearDownloads).is_empty());
        assert_eq!(app.state.browser.downloads.len(), 1, "only what is still fetched stays");
        assert_eq!(app.state.browser.downloads[0].id, 9);

        // Going back to the browser leaves it as it was: it was never
        // stopped.
        app.state.browser.phase = BrowserPhase::Ready;
        tap_back(&mut app, &f, &i, 60);
        assert_eq!(app.screen(), Screen::Browser);
        assert_eq!(app.state.browser.phase, BrowserPhase::Ready);
    }
}
